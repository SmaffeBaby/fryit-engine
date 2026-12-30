use super::project::*;
use crate::items::Item;
use sqlx::{postgres::PgConnectOptions, Connection, PgConnection, Row};
use std::error::Error;
use std::future::Future;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn run<T>(future: impl Future<Output = Result<T>>) -> Result<T> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(future)
}

async fn connect() -> Result<PgConnection> {
    let options = match std::env::var("DATABASE_URL") {
        Ok(url) => url.parse()?,
        Err(std::env::VarError::NotPresent) => PgConnectOptions::new()
            .socket(std::env::current_dir()?.join(".postgres"))
            .port(55432)
            .username("fryit")
            .database("postgres"),
        Err(e) => return Err(e.into()),
    };
    let mut connection = PgConnection::connect_with(&options).await.map_err(|e| {
        format!("PostgreSQL: {e}. Запустите sh Engine/postgres.sh или задайте DATABASE_URL")
    })?;
    sqlx::query("SET search_path TO fryit")
        .execute(&mut connection)
        .await?;
    Ok(connection)
}

impl Project {
    pub fn load() -> Result<Self> {
        run(async {
            let mut connection = connect().await?;
            let mut tx = connection.begin().await?;
            sqlx::query("SELECT pg_advisory_xact_lock(187541901)")
                .execute(&mut *tx)
                .await?;
            let exists: bool = sqlx::query_scalar("SELECT to_regnamespace('fryit') IS NOT NULL")
                .fetch_one(&mut *tx)
                .await?;
            if !exists {
                sqlx::raw_sql(include_str!("../Games/Massacre/project.sql"))
                    .execute(&mut *tx)
                    .await?;
            }
            // Existing projects predate the floor plan. Null coordinates use the initial layout.
            if exists && !sqlx::query_scalar::<_,bool>(
                "SELECT EXISTS(SELECT FROM pg_attribute WHERE attrelid='locations'::regclass AND attname='map_x' AND NOT attisdropped)"
            ).fetch_one(&mut *tx).await? {
                sqlx::query("ALTER TABLE locations ADD COLUMN map_x real, ADD COLUMN map_z real, ADD CHECK ((map_x IS NULL) = (map_z IS NULL))")
                    .execute(&mut *tx).await?;
            }
            tx.commit().await?;
            Self::read(&mut connection).await
        })
    }

    async fn read(connection: &mut PgConnection) -> Result<Self> {
        let mut tx = connection.begin().await?;
        sqlx::raw_sql("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ")
            .execute(&mut *tx)
            .await?;
        let settings = sqlx::query("SELECT * FROM game")
            .fetch_one(&mut *tx)
            .await?;
        let mut rooms = Vec::new();
        for row in sqlx::query("SELECT * FROM locations ORDER BY id")
            .fetch_all(&mut *tx)
            .await?
        {
            if row.try_get::<i32, _>("id")? as usize != rooms.len() {
                return Err("Нарушена нумерация локаций".into());
            }
            rooms.push(Room {
                name: row.try_get("name")?,
                scene: row.try_get("scene")?,
                #[cfg(any(feature = "studio", test))]
                floor: row.try_get("floor")?,
                #[cfg(any(feature = "studio", test))]
                map_position: row
                    .try_get::<Option<f32>, _>("map_x")?
                    .zip(row.try_get("map_z")?)
                    .map(|(x, z)| [x, z]),
                spawn: point(&row)?,
                yaw: row.try_get("yaw")?,
                doors: std::array::from_fn(|_| Exit {
                    feet: [0.; 3],
                    target: None,
                }),
                objects: vec![],
            });
        }
        let exits = sqlx::query("SELECT * FROM doors")
            .fetch_all(&mut *tx)
            .await?;
        if exits.len() != rooms.len() * 2 {
            return Err("Для каждой локации нужны две позиции дверей".into());
        }
        for row in exits {
            let room = row.try_get::<i32, _>("location")? as usize;
            rooms[room].doors[row.try_get::<i16, _>("side")? as usize] = Exit {
                target: row.try_get::<Option<i32>, _>("target")?.map(|n| n as usize),
                feet: point(&row)?,
            };
        }
        for row in sqlx::query("SELECT * FROM objects ORDER BY location, ordinal")
            .fetch_all(&mut *tx)
            .await?
        {
            let item = match row.try_get::<&str, _>("kind")? {
                "drink" => Item::EnergyDrink,
                "flashlight" => Item::Flashlight {
                    on: row.try_get("light_on")?,
                },
                _ => return Err("Неизвестный предмет".into()),
            };
            rooms[row.try_get::<i32, _>("location")? as usize]
                .objects
                .push(Object {
                    item,
                    position: point(&row)?,
                });
        }
        let mut story = vec![];
        for row in sqlx::query("SELECT * FROM stages ORDER BY id")
            .fetch_all(&mut *tx)
            .await?
        {
            if row.try_get::<i32, _>("id")? as usize != story.len() {
                return Err("Нарушена нумерация этапов".into());
            }
            story.push(Node {
                text: row.try_get("description")?,
                branches: vec![],
            });
        }
        for row in sqlx::query("SELECT * FROM branches ORDER BY stage,location,action")
            .fetch_all(&mut *tx)
            .await?
        {
            let action = match row.try_get::<&str, _>("action")? {
                "enter" => Action::Enter,
                "drink" => Action::Drink,
                "flashlight" => Action::Lamp,
                "interact" => Action::Interact,
                _ => return Err("Неизвестное действие".into()),
            };
            story[row.try_get::<i32, _>("stage")? as usize]
                .branches
                .push(Branch {
                    room: row.try_get::<i32, _>("location")? as usize,
                    action,
                    next: row.try_get::<i32, _>("destination")? as usize,
                });
        }
        let project = Self {
            #[cfg(any(feature = "studio", test))]
            revision: settings.try_get("revision")?,
            start: settings.try_get::<i32, _>("start_location")? as usize,
            first: settings
                .try_get::<Option<i32>, _>("first_stage")?
                .unwrap_or_default() as usize,
            flashlight: settings.try_get("flashlight_on")?,
            rooms,
            story,
        };
        project.validate()?;
        tx.commit().await?;
        Ok(project)
    }

    #[cfg(feature = "studio")]
    pub fn save(&mut self) -> Result<()> {
        self.validate()?;
        run(async { self.write(&mut connect().await?).await })?;
        self.revision += 1;
        Ok(())
    }

    #[cfg(any(feature = "studio", test))]
    async fn write(&self, connection: &mut PgConnection) -> Result<()> {
        let mut tx = connection.begin().await?;

        let revision: i64 = sqlx::query_scalar("SELECT revision FROM game FOR UPDATE")
            .fetch_one(&mut *tx)
            .await?;
        if revision != self.revision {
            return Err("Проект уже изменён. Перезапустите игру для загрузки новой версии.".into());
        }
        // A project is one versioned snapshot. Replace dependents before their parents.
        sqlx::raw_sql(
            "DELETE FROM game;
             DELETE FROM branches;
             DELETE FROM stages;
             DELETE FROM objects;
             DELETE FROM doors;
             DELETE FROM locations;",
        )
        .execute(&mut *tx)
        .await?;
        for (i, room) in self.rooms.iter().enumerate() {
            let [x, y, z] = room.spawn;
            sqlx::query(
                "INSERT INTO locations (id,name,scene,floor,x,y,z,yaw,map_x,map_z)
                         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
            )
            .bind(i as i32)
            .bind(&room.name)
            .bind(&room.scene)
            .bind(room.floor)
            .bind(x)
            .bind(y)
            .bind(z)
            .bind(room.yaw)
            .bind(room.map_position.map(|pos| pos[0]))
            .bind(room.map_position.map(|pos| pos[1]))
            .execute(&mut *tx)
            .await?;
        }
        for (i, room) in self.rooms.iter().enumerate() {
            for (side, door) in room.doors.iter().enumerate() {
                let [x, y, z] = door.feet;
                sqlx::query(
                    "INSERT INTO doors (location,side,target,x,y,z) VALUES ($1,$2,$3,$4,$5,$6)",
                )
                .bind(i as i32)
                .bind(side as i16)
                .bind(door.target.map(|t| t as i32))
                .bind(x)
                .bind(y)
                .bind(z)
                .execute(&mut *tx)
                .await?;
            }
            for (j, object) in room.objects.iter().enumerate() {
                let (kind, on) = match object.item {
                    Item::EnergyDrink => ("drink", None),
                    Item::Flashlight { on } => ("flashlight", Some(on)),
                };
                let [x, y, z] = object.position;
                sqlx::query("INSERT INTO objects (location,ordinal,kind,light_on,x,y,z) VALUES ($1,$2,$3,$4,$5,$6,$7)")
                    .bind(i as i32)
            .bind(j as i32)
            .bind(kind)
            .bind(on)
            .bind(x)
            .bind(y)
            .bind(z)
            .execute(&mut *tx).await?;
            }
        }
        for (i, node) in self.story.iter().enumerate() {
            sqlx::query("INSERT INTO stages (id,description) VALUES ($1,$2)")
                .bind(i as i32)
                .bind(&node.text)
                .execute(&mut *tx)
                .await?;
        }
        for (i, node) in self.story.iter().enumerate() {
            for branch in &node.branches {
                let action = match branch.action {
                    Action::Enter => "enter",
                    Action::Lamp => "flashlight",
                    Action::Drink => "drink",
                    Action::Interact => "interact",
                };
                sqlx::query(
                    "INSERT INTO branches (stage,location,action,destination) VALUES ($1,$2,$3,$4)",
                )
                .bind(i as i32)
                .bind(branch.room as i32)
                .bind(action)
                .bind(branch.next as i32)
                .execute(&mut *tx)
                .await?;
            }
        }
        sqlx::query("INSERT INTO game (start_location,flashlight_on,first_stage,revision) VALUES ($1,$2,$3,$4)")
            .bind(self.start as i32)
            .bind(self.flashlight)
            .bind((!self.story.is_empty()).then_some(self.first as i32))
            .bind(revision+1)
            .execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(())
    }
}

fn point(row: &sqlx::postgres::PgRow) -> sqlx::Result<[f32; 3]> {
    Ok([row.try_get("x")?, row.try_get("y")?, row.try_get("z")?])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires PostgreSQL"]
    fn postgres_project_round_trip() -> Result<()> {
        run(async {
            let mut connection = connect().await?;
            // Only temporary tables on this test connection receive edits.
            let (_, tables) = include_str!("../Games/Massacre/project.sql")
                .split_once("CREATE TABLE locations")
                .unwrap();
            let sql = format!("SET search_path TO pg_temp; CREATE TABLE locations{tables}");
            sqlx::raw_sql(&sql.replace("CREATE TABLE", "CREATE TEMP TABLE"))
                .execute(&mut connection)
                .await?;
            let mut project = Project::read(&mut connection).await?;
            for i in 0..project.rooms.len() {
                let scene = crate::door::Scene::room(&project, i)?;
                assert_eq!(scene.doors.len(), 2);
                let world = if i == 0 {
                    crate::massacre::corridor()
                } else {
                    crate::importer::load(&crate::massacre::scene_path(std::path::Path::new(
                        &project.rooms[i].scene,
                    )))?
                };
                let original = crate::level::Player::new(&world)?;
                assert!(original.eye().abs_diff_eq(scene.player.eye(), 0.001));
                assert_eq!(original.pickups.len(), scene.player.pickups.len());
                for o in original.pickups {
                    assert!(scene
                        .player
                        .pickups
                        .iter()
                        .any(|p| p.item == o.item && p.position.abs_diff_eq(o.position, 0.001)));
                }
            }
            project.start = 1;
            project.rooms[1].floor = -3;
            project.rooms[1].map_position = Some([17.5, -22.]);
            project.rooms[1].spawn = [0., 0., 2.55];
            project.rooms[0].doors[0].target = None;
            project.flashlight = None;
            project.rooms[1].objects.push(Object {
                item: Item::Flashlight { on: false },
                position: [0., 0., 2.4],
            });
            project.story = vec![
                Node {
                    text: "Выберите путь".into(),
                    branches: vec![
                        Branch {
                            room: 1,
                            action: Action::Lamp,
                            next: 1,
                        },
                        Branch {
                            room: 0,
                            action: Action::Interact,
                            next: 2,
                        },
                    ],
                },
                Node {
                    text: "Свет".into(),
                    branches: vec![],
                },
                Node {
                    text: "Темнота".into(),
                    branches: vec![],
                },
            ];
            project.write(&mut connection).await?;
            assert!(project.write(&mut connection).await.is_err());
            let saved = Project::read(&mut connection).await?;
            assert_eq!(saved.revision, 1);
            assert_eq!(saved.rooms[1].floor, -3);
            assert_eq!(saved.rooms[1].map_position, Some([17.5, -22.]));
            assert_eq!(saved.rooms[1].spawn, [0., 0., 2.55]);
            assert_eq!(saved.doors(0).len(), 1);
            let mut player = crate::door::Scene::load(&saved, None)?.player;
            assert!(player.inventory.flashlight().is_none());
            let id = player.look_at_closest_pickup();
            let mut hud = crate::hud::Hud::default();
            assert_eq!(
                hud.collect(&mut player, id),
                Some(Item::Flashlight { on: false })
            );
            let mut stage = saved.first;
            saved.advance(&mut stage, 0, Action::Lamp);
            assert_eq!(stage, 0);
            saved.advance(&mut stage, 1, Action::Lamp);
            assert_eq!(stage, 1);
            let mut alternative = saved.first;
            saved.advance(&mut alternative, 0, Action::Interact);
            assert_eq!(alternative, 2);
            Ok(())
        })
    }
}

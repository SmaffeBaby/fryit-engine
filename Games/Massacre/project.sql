CREATE SCHEMA fryit;
SET LOCAL search_path TO fryit;

CREATE TABLE locations (
    id integer PRIMARY KEY CHECK (id >= 0),
    name text NOT NULL UNIQUE,
    scene text NOT NULL,
    floor integer NOT NULL,
    x real NOT NULL, y real NOT NULL, z real NOT NULL,
    yaw real NOT NULL,
    map_x real, map_z real,
    CHECK ((map_x IS NULL) = (map_z IS NULL))
);

CREATE TABLE doors (
    location integer REFERENCES locations,
    side smallint CHECK (side IN (0, 1)),
    target integer REFERENCES locations,
    x real NOT NULL, y real NOT NULL, z real NOT NULL,
    PRIMARY KEY (location, side),
    CHECK (target <> location)
);

CREATE TABLE objects (
    location integer REFERENCES locations,
    ordinal integer,
    kind text NOT NULL CHECK (kind IN ('drink','flashlight')),
    light_on boolean,
    x real NOT NULL, y real NOT NULL, z real NOT NULL,
    PRIMARY KEY (location, ordinal),
    CHECK ((kind = 'flashlight') = (light_on IS NOT NULL))
);

CREATE TABLE stages (
    id integer PRIMARY KEY CHECK (id >= 0),
    description text NOT NULL
);

CREATE TABLE branches (
    stage integer REFERENCES stages,
    location integer REFERENCES locations,
    action text CHECK (action IN ('enter','drink','flashlight','interact')),
    destination integer NOT NULL REFERENCES stages,
    PRIMARY KEY (stage, location, action),
    CHECK (stage <> destination)
);

CREATE TABLE game (
    singleton boolean PRIMARY KEY DEFAULT true CHECK (singleton),
    start_location integer NOT NULL REFERENCES locations,
    flashlight_on boolean,
    first_stage integer REFERENCES stages,
    revision bigint NOT NULL DEFAULT 0
);

INSERT INTO locations (id,name,scene,floor,x,y,z,yaw) VALUES
    (0, 'ServiceCorridor', 'ServiceCorridor', 1, 0, 0, 4, 0),
    (1, 'Basement', 'Basement', -1, 0, 0, 2.81, 0),
    (2, 'Corridor', 'Corridor', 1, 2, 1, 4, 0);

INSERT INTO doors VALUES
    (0, 0, 2, 0, 0, 5.86), (0, 1, 1, 0, 0, -17.86),
    (1, 0, 0, 0, 0, 3.135), (1, 1, 2, 0, 0, -11.52),
    (2, 0, 1, 2, 1, 5.75), (2, 1, 0, 2, 1, -9.69);

INSERT INTO objects VALUES
    (0, 0, 'drink', NULL, 1.35, 1.1, -1),
    (0, 1, 'drink', NULL, -1.32, 1.1, -8),
    (2, 0, 'drink', NULL, 3, 2, -1);

INSERT INTO game (start_location, flashlight_on) VALUES (0, true);

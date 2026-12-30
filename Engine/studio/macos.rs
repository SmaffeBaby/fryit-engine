use std::{env, fs, io, os::unix::process::CommandExt, path::Path, process::Command};

const APP: &str = "Fryit Studio.app";
const EXECUTABLE: &str = "Contents/MacOS/Fryit Studio";

pub(super) fn project_root() -> io::Result<Option<std::path::PathBuf>> {
    let exe = env::current_exe()?;
    if !exe.ends_with(Path::new(APP).join(EXECUTABLE)) {
        return Ok(None);
    }
    Ok(exe.ancestors().nth(4).map(Path::to_owned))
}

// Cargo builds the game and Studio from one crate. Only the Studio process
// needs a bundle with its own Dock identity.
pub(super) fn launch() -> io::Result<()> {
    let app = env::current_dir()?.join(APP);
    let executable = app.join(EXECUTABLE);
    let resources = app.join("Contents/Resources");
    let source = env::current_exe()?;
    if !executable.exists()
        || fs::metadata(&source)?.modified()? > fs::metadata(&executable)?.modified()?
    {
        fs::create_dir_all(&resources)?;
        fs::create_dir_all(app.join("Contents/MacOS"))?;
        fs::write(
            app.join("Contents/Info.plist"),
            include_str!("macos/Info.plist"),
        )?;
        fs::write(
            resources.join("FryitStudio.icns"),
            include_bytes!("macos/FryitStudio.icns"),
        )?;
        // Never overwrite the executable mapped into a running window.
        let temp = app.join("Contents/MacOS/studio.new");
        fs::copy(source, &temp)?;
        fs::rename(temp, &executable)?;
        if !Command::new("/usr/bin/codesign")
            .args(["--force", "--sign", "-"])
            .arg(&app)
            .status()?
            .success()
        {
            return Err(io::Error::other("Не удалось подписать Fryit Studio.app"));
        }
    }
    Err(Command::new(executable).exec())
}

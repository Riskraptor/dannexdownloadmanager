//! Windows: the setup (run silently, DDM brought back when it doesn't finish) and the zips (the
//! programs swapped in their folder, all or nothing).

use std::path::Path;
use std::process::Command;

use mdm_tools::update as tools;

use super::super::cut;
use super::super::installed::setup_mode;
use super::super::job::Shared;
use super::super::{Failure, Next, Phase};
use super::{
    Here, drop_stage, fresh_stage, has_program, no_return, restart, room, size_of, test_hold,
};

/// The environment the setup's shell finds its paths in (paths of any characters never pass
/// through its command line's quoting). The setup is Windows' alone.
#[cfg_attr(not(windows), allow(dead_code))]
const SETUP_VAR: &str = "MDM_UPDATE_SETUP";
#[cfg_attr(not(windows), allow(dead_code))]
const EXE_VAR: &str = "MDM_UPDATE_EXE";
/// Which copy it updates: this one, though Windows may list another (`update::installed`).
#[cfg_attr(not(windows), allow(dead_code))]
const MODE_VAR: &str = "DDM_UPDATE_MODE";
#[cfg_attr(not(windows), allow(dead_code))]
const DIR_VAR: &str = "DDM_UPDATE_DIR";

/// What the shell runs (`cmd.exe` + this): the setup, silent, waited for; when it ends with an
/// error (its password prompt declined, an error), this copy started again with `/updated`.
#[cfg_attr(not(windows), allow(dead_code))]
pub const SETUP_SHELL: &str = "/d /c start \"\" /wait \"%MDM_UPDATE_SETUP%\" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /relaunch=1 %DDM_UPDATE_MODE% /DIR=\"%DDM_UPDATE_DIR%\" & if errorlevel 1 start \"\" \"%MDM_UPDATE_EXE%\" /updated";

/// The setup closes DDM itself if it still runs (/exit), installs where this copy is (its folder
/// and install mode said, asking for the administrator when that is everyone's: left to itself it
/// may find another copy of DDM first), and starts it again
/// (/relaunch, tools/installer/mdm.iss). Run through a shell that starts this copy again when
/// the setup doesn't finish (its password prompt declined, an error): DDM isn't left closed,
/// and says so (`Pending`).
pub(super) fn setup(file: &Path, here: &Here, sh: &Shared) -> Result<Next, Failure> {
    no_return(sh, Phase::Replacing)?;
    #[cfg(windows)]
    let entries = crate::win32::installed();
    #[cfg(not(windows))]
    let entries = [];
    let mode = setup_mode(&here.dir, &entries, || tools::writable(&here.dir));
    tracing::info!("update: the setup runs with {mode}");
    Ok(Next::Restart(Box::new(installer_command(file, here, mode))))
}

/// The portable or plain zip: unpacked beside the programs, then swapped in all or nothing,
/// `keep` (a portable copy's `data`) left as it is.
pub(super) fn zip(file: &Path, here: &Here, keep: &[&str], sh: &Shared) -> Result<Next, Failure> {
    let dir = &here.dir;
    if !tools::writable(dir) {
        return Err(Failure::NoAccess(dir.clone()));
    }
    let need = tools::unpacked_size(file).unwrap_or(size_of(file).saturating_mul(3));
    room(dir, need)?;
    let stage = fresh_stage(dir)?;
    let new = tools::unzip_until(file, &stage, &|| sh.stopped())
        .map(|_| tools::single_folder(&stage))
        .map_err(|e| Failure::from_tools(&e))
        .and_then(|new| has_program(new, &here.exe_name));
    let new = new.inspect_err(|_| drop_stage(&stage))?;
    test_hold("MDM_TEST_UPDATE_PREPARE_HOLD", sh);
    no_return(sh, Phase::Replacing).inspect_err(|_| drop_stage(&stage))?;
    let swapped = cut::swap(&new, dir, keep, &here.exe_name);
    drop_stage(&stage);
    swapped.map_err(|e| Failure::from_tools(&e))?;
    tools::remove_former(dir);
    Ok(restart(&here.exe))
}

/// The command that runs the downloaded setup `setup` (see [`SETUP_SHELL`]), with no window of
/// its own, over this copy (`here`), installed as `mode` says.
#[cfg(windows)]
fn installer_command(setup: &Path, here: &Here, mode: &str) -> Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let shell = std::env::var_os("SystemRoot")
        .map(|r| std::path::PathBuf::from(r).join("System32").join("cmd.exe"))
        .unwrap_or_else(|| std::path::PathBuf::from("cmd.exe"));
    let mut cmd = Command::new(shell);
    cmd.env(SETUP_VAR, setup)
        .env(EXE_VAR, &here.exe)
        .env(MODE_VAR, mode)
        .env(DIR_VAR, &here.dir)
        .raw_arg(SETUP_SHELL)
        .creation_flags(CREATE_NO_WINDOW);
    cmd
}

/// The setup is Windows' alone (`cfg` for the build elsewhere: no copy elsewhere is one).
#[cfg(not(windows))]
fn installer_command(setup: &Path, _here: &Here, mode: &str) -> Command {
    let mut cmd = Command::new(setup);
    cmd.args([
        "/VERYSILENT",
        "/SUPPRESSMSGBOXES",
        "/NORESTART",
        "/relaunch=1",
        mode,
    ]);
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The setup runs through a shell that starts this copy again when the setup ends in an
    /// error; its paths come through the environment, never through the command line's quotes.
    #[test]
    fn the_setup_runs_silently_and_brings_ddm_back_if_it_stops() {
        assert!(SETUP_SHELL.starts_with("/d /c start \"\" /wait \"%MDM_UPDATE_SETUP%\" "));
        for arg in [
            "/VERYSILENT",
            "/SUPPRESSMSGBOXES",
            "/NORESTART",
            "/relaunch=1",
            " %DDM_UPDATE_MODE% /DIR=\"%DDM_UPDATE_DIR%\" ",
        ] {
            assert!(SETUP_SHELL.contains(arg), "{arg}");
        }
        assert!(
            SETUP_SHELL.ends_with(" & if errorlevel 1 start \"\" \"%MDM_UPDATE_EXE%\" /updated")
        );
        for var in [SETUP_VAR, EXE_VAR, MODE_VAR, DIR_VAR] {
            assert!(SETUP_SHELL.contains(&format!("%{var}%")), "{var}");
        }
        // It may be told which copy to update.
        let iss = include_str!("../../../../../tools/installer/mdm.iss");
        assert!(iss.contains("PrivilegesRequiredOverridesAllowed=dialog"));
        // The setup starts DDM with the same switch (tools/installer/mdm.iss).
        assert!(iss.contains("Parameters: \"/updated\""));
        assert!(iss.contains("{param:relaunch|0}"));
    }

    /// The setup puts the program in after every other file: cut off before its end, it leaves
    /// the old DDM to say so, never a new one beside old helpers.
    #[test]
    fn the_setup_puts_the_program_in_last() {
        let iss = include_str!("../../../../../tools/installer/mdm.iss");
        let files = iss.split("\n[Files]").nth(1).unwrap();
        let files = files.split("\n[").next().unwrap();
        let last = files.lines().rfind(|l| l.starts_with("Source:")).unwrap();
        assert!(last.starts_with("Source: \"{#Bin}\\{#AppExe}\""), "{last}");
        assert_eq!(files.matches("{#AppExe}").count(), 1);
    }
}

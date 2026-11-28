//! Windows: the setup (run silently, DDM brought back when it doesn't finish) and the zips (the
//! programs swapped in their folder, all or nothing).

use std::path::Path;
use std::process::Command;

use mdm_tools::update as tools;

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

/// What the shell runs (`cmd.exe` + this): the setup, silent, waited for; when it ends with an
/// error (its password prompt declined, an error), this copy started again with `/updated`.
#[cfg_attr(not(windows), allow(dead_code))]
pub const SETUP_SHELL: &str = "/d /c start \"\" /wait \"%MDM_UPDATE_SETUP%\" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /relaunch=1 & if errorlevel 1 start \"\" \"%MDM_UPDATE_EXE%\" /updated";

/// The setup closes DDM itself if it still runs (/exit), installs where it was (the same install
/// mode, asking for the administrator when that was everyone's), and starts it again
/// (/relaunch, tools/installer/mdm.iss). Run through a shell that starts this copy again when
/// the setup doesn't finish (its password prompt declined, an error): DDM isn't left closed,
/// and says so (`Pending`).
pub(super) fn setup(file: &Path, here: &Here, sh: &Shared) -> Result<Next, Failure> {
    no_return(sh, Phase::Replacing)?;
    Ok(Next::Restart(Box::new(installer_command(file, &here.exe))))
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
    let swapped = tools::swap_in(&new, dir, keep, &[&here.exe_name]);
    drop_stage(&stage);
    swapped.map_err(|e| Failure::from_tools(&e))?;
    tools::remove_former(dir);
    Ok(restart(&here.exe))
}

/// The command that runs the downloaded setup `setup` (see [`SETUP_SHELL`]), with no window of
/// its own; `exe` is this copy.
#[cfg(windows)]
fn installer_command(setup: &Path, exe: &Path) -> Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let shell = std::env::var_os("SystemRoot")
        .map(|r| std::path::PathBuf::from(r).join("System32").join("cmd.exe"))
        .unwrap_or_else(|| std::path::PathBuf::from("cmd.exe"));
    let mut cmd = Command::new(shell);
    cmd.env(SETUP_VAR, setup)
        .env(EXE_VAR, exe)
        .raw_arg(SETUP_SHELL)
        .creation_flags(CREATE_NO_WINDOW);
    cmd
}

/// The setup is Windows' alone (`cfg` for the build elsewhere: no copy elsewhere is one).
#[cfg(not(windows))]
fn installer_command(setup: &Path, _exe: &Path) -> Command {
    let mut cmd = Command::new(setup);
    cmd.args([
        "/VERYSILENT",
        "/SUPPRESSMSGBOXES",
        "/NORESTART",
        "/relaunch=1",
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
        ] {
            assert!(SETUP_SHELL.contains(arg), "{arg}");
        }
        assert!(
            SETUP_SHELL.ends_with(" & if errorlevel 1 start \"\" \"%MDM_UPDATE_EXE%\" /updated")
        );
        assert!(SETUP_SHELL.contains(SETUP_VAR) && SETUP_SHELL.contains(EXE_VAR));
        // The setup starts DDM with the same switch (tools/installer/mdm.iss).
        let iss = include_str!("../../../../../tools/installer/mdm.iss");
        assert!(iss.contains("Parameters: \"/updated\""));
        assert!(iss.contains("{param:relaunch|0}"));
    }
}

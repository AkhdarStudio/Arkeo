//! "Open PDFs in Arkeo": what puts the viewer window (`viewer.rs`) in Windows' "Open with" list
//! for `.pdf` files.
//!
//! Only `HKCU\Software\Classes` is touched, and only when the user turns the setting on
//! (Settings › Startup › "Open PDFs in Arkeo"), never the default handler: Windows lets a program
//! ask to be one of the choices, and only its own Settings › Default apps makes one the choice.
//!
//! Two entries, both the documented way:
//! - the `Arkeo.Pdf` program class: the type's name as Windows shows it, Arkeo's icon, and
//!   `"<arkeo.exe>" --view "%1"`, listed under `.pdf`'s `OpenWithProgids` (the list that button
//!   reads);
//! - `Applications\<exe>` with its `SupportedTypes`, which is the list Windows shows when a file
//!   is opened with "Choose another app", so Arkeo is there even before the class is picked.
//!
//! [`remove`] deletes only what [`install`] wrote: every value first, then the keys Arkeo created,
//! deepest first, and only while nothing else is left in them.

use std::path::Path;

use crate::folder_handler::{Error, RegValue, Registry};

/// Arkeo's name in Windows' lists.
pub const APP_NAME: &str = "Arkeo";
/// The program class Arkeo registers for PDFs.
pub const PROG_ID: &str = "Arkeo.Pdf";
/// The argument that opens a file in the viewer window (`crates/app/src/viewer.rs`); the shell
/// passes the file after it.
pub const VIEW_ARG: &str = "--view";
/// The type's name, as "Open with" shows it beside Arkeo's name.
const TYPE_NAME: &str = "Arkeo PDF";

const CLASSES: &str = r"Software\Classes";
/// The program class: its name, its icon and the command that opens a file.
const PROG_KEY: &str = r"Software\Classes\Arkeo.Pdf";
const PROG_ICON: &str = r"Software\Classes\Arkeo.Pdf\DefaultIcon";
const PROG_COMMAND: &str = r"Software\Classes\Arkeo.Pdf\shell\open\command";
/// `.pdf`'s list of programs that offer themselves, which "Open with" reads.
const OPEN_WITH: &str = r"Software\Classes\.pdf\OpenWithProgids";
/// `Applications\<exe>`: the key that puts a program in "Choose another app" for its types.
const APP_NAME_VALUE: &str = "FriendlyAppName";

/// The exe's own key under `Applications`, `None` for a path with no file name.
#[must_use]
pub fn app_key(exe: &Path) -> Option<String> {
    exe.file_name()
        .map(|name| format!(r"{CLASSES}\Applications\{}", name.to_string_lossy()))
}

/// What the shell runs for a PDF: the exe quoted, then the viewer's argument and the file.
#[must_use]
pub fn command_line(exe: &Path) -> String {
    format!(r#""{}" {VIEW_ARG} "%1""#, exe.display())
}

/// One value of the registration: its key, the value's name (empty for a key's default value),
/// and its data.
type Entry = (String, String, RegValue);

/// Every value the registration is made of, in the order it is written: the program class first,
/// so `.pdf` never lists an id whose command is missing.
fn wanted(exe: &Path) -> Option<Vec<Entry>> {
    let app = app_key(exe)?;
    let command = RegValue::sz(&command_line(exe));
    Some(vec![
        (PROG_KEY.to_owned(), String::new(), RegValue::sz(TYPE_NAME)),
        (
            PROG_ICON.to_owned(),
            String::new(),
            RegValue::sz(&format!(r#""{}",0"#, exe.display())),
        ),
        (PROG_COMMAND.to_owned(), String::new(), command.clone()),
        (OPEN_WITH.to_owned(), PROG_ID.to_owned(), RegValue::sz("")),
        (
            app.clone(),
            APP_NAME_VALUE.to_owned(),
            RegValue::sz(APP_NAME),
        ),
        (
            format!(r"{app}\SupportedTypes"),
            ".pdf".to_owned(),
            RegValue::sz(""),
        ),
        (format!(r"{app}\shell\open\command"), String::new(), command),
    ])
}

/// Puts Arkeo in "Open with" for PDFs, writing only the values that differ (so it can run on every
/// start). Returns how many it wrote: `0` when everything was in place.
pub fn install(reg: &dyn Registry, exe: &Path) -> Result<usize, Error> {
    let Some(wanted) = wanted(exe) else {
        return Ok(0);
    };
    let mut written = 0;
    for (key, value, data) in wanted {
        if reg.read(&key, &value)?.as_ref() == Some(&data) {
            continue;
        }
        reg.write(&key, &value, &data)?;
        written += 1;
    }
    Ok(written)
}

/// Takes Arkeo out of "Open with" for PDFs again, leaving every other program's values alone.
pub fn remove(reg: &dyn Registry, exe: &Path) -> Result<(), Error> {
    let (Some(wanted), Some(app)) = (wanted(exe), app_key(exe)) else {
        return Ok(());
    };
    // A value is deleted only while it is still the one Arkeo wrote: a program that put its own
    // text under the same key keeps it.
    for (key, value, data) in wanted {
        if reg.read(&key, &value)?.as_ref() == Some(&data) {
            reg.delete_value(&key, &value)?;
        }
    }
    // Deepest first, so a key is empty by the time it is looked at.
    let created = [
        format!(r"{app}\shell\open\command"),
        format!(r"{app}\shell\open"),
        format!(r"{app}\shell"),
        format!(r"{app}\SupportedTypes"),
        app,
        PROG_COMMAND.to_owned(),
        r"Software\Classes\Arkeo.Pdf\shell\open".to_owned(),
        r"Software\Classes\Arkeo.Pdf\shell".to_owned(),
        PROG_ICON.to_owned(),
        PROG_KEY.to_owned(),
        OPEN_WITH.to_owned(),
        r"Software\Classes\.pdf".to_owned(),
    ];
    for key in created {
        reg.delete_key_if_empty(&key)?;
    }
    Ok(())
}

/// Whether Arkeo is in "Open with" for PDFs now.
#[must_use]
pub fn installed(reg: &dyn Registry, exe: &Path) -> bool {
    let Some(app) = app_key(exe) else {
        return false;
    };
    let command = RegValue::sz(&command_line(exe));
    reg.read(OPEN_WITH, PROG_ID).is_ok_and(|v| v.is_some())
        && reg
            .read(&format!(r"{app}\shell\open\command"), "")
            .is_ok_and(|v| v.as_ref() == Some(&command))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folder_handler::MemoryRegistry;

    const EXE: &str = r"C:\Program Files\Arkeo\arkeo.exe";

    fn exe() -> &'static Path {
        Path::new(EXE)
    }

    #[test]
    fn the_command_starts_the_viewer_on_the_file() {
        assert_eq!(
            command_line(exe()),
            r#""C:\Program Files\Arkeo\arkeo.exe" --view "%1""#
        );
        // A path with a quote in it stays one argument (no such path can exist on Windows, and the
        // exe's own name comes from Windows, not from the settings file).
        assert!(command_line(Path::new(r"C:\x y\arkeo.exe")).contains(r#""C:\x y\arkeo.exe""#));
    }

    #[test]
    fn open_with_lists_arkeo_and_a_second_run_writes_nothing() {
        let reg = MemoryRegistry::default();
        assert_eq!(reg.snapshot(), Vec::new());
        assert!(install(&reg, exe()).unwrap() > 0);
        assert!(installed(&reg, exe()));
        assert_eq!(
            reg.text(OPEN_WITH, PROG_ID).as_deref(),
            Some(""),
            "the class is listed under .pdf"
        );
        assert_eq!(
            reg.text(PROG_COMMAND, "").as_deref(),
            Some(r#""C:\Program Files\Arkeo\arkeo.exe" --view "%1""#)
        );
        assert_eq!(
            reg.text(r"Software\Classes\Applications\arkeo.exe", APP_NAME_VALUE)
                .as_deref(),
            Some(APP_NAME)
        );
        assert_eq!(
            reg.text(
                r"Software\Classes\Applications\arkeo.exe\SupportedTypes",
                ".pdf"
            )
            .as_deref(),
            Some(""),
            "the type Arkeo offers itself for"
        );
        // Starting Arkeo again changes nothing in the registry.
        assert_eq!(install(&reg, exe()).unwrap(), 0);
    }

    #[test]
    fn removing_leaves_what_another_program_wrote() {
        let reg = MemoryRegistry::default();
        // Another PDF program's entries, under the same keys.
        reg.put(OPEN_WITH, "Other.Pdf", "");
        reg.put(
            r"Software\Classes\Applications\arkeo.exe\SupportedTypes",
            ".txt",
            "",
        );
        install(&reg, exe()).unwrap();
        // A program that took the open command over after Arkeo wrote it.
        reg.put(
            r"Software\Classes\Applications\arkeo.exe\shell\open\command",
            "",
            r#""C:\Other\other.exe" "%1""#,
        );
        remove(&reg, exe()).unwrap();
        assert!(!installed(&reg, exe()));
        assert_eq!(reg.text(OPEN_WITH, "Other.Pdf").as_deref(), Some(""));
        assert_eq!(
            reg.text(
                r"Software\Classes\Applications\arkeo.exe\shell\open\command",
                ""
            )
            .as_deref(),
            Some(r#""C:\Other\other.exe" "%1""#),
            "a command that is no longer Arkeo's is left alone"
        );
        assert_eq!(
            reg.text(
                r"Software\Classes\Applications\arkeo.exe\SupportedTypes",
                ".txt"
            )
            .as_deref(),
            Some("")
        );
        // What was only Arkeo's is gone, down to the keys it created.
        assert!(!reg.key_exists(PROG_KEY).unwrap());
        assert!(!reg.key_exists(PROG_COMMAND).unwrap());
        assert!(!reg.key_exists(r"Software\Classes\Arkeo.Pdf\shell").unwrap());
        // The rest of an entry somebody else uses stays.
        assert!(reg.key_exists(OPEN_WITH).unwrap());
        assert!(
            reg.key_exists(r"Software\Classes\Applications\arkeo.exe")
                .unwrap()
        );
    }

    #[test]
    fn removing_twice_is_harmless() {
        let reg = MemoryRegistry::default();
        install(&reg, exe()).unwrap();
        remove(&reg, exe()).unwrap();
        let after_first = reg.snapshot();
        remove(&reg, exe()).unwrap();
        assert_eq!(reg.snapshot(), after_first, "nothing left to remove");
    }

    #[test]
    fn an_install_from_elsewhere_is_replaced_by_this_exe() {
        let reg = MemoryRegistry::default();
        install(&reg, Path::new(r"D:\old\arkeo.exe")).unwrap();
        install(&reg, exe()).unwrap();
        assert!(installed(&reg, exe()));
        assert_eq!(
            reg.text(PROG_COMMAND, "").as_deref(),
            Some(r#""C:\Program Files\Arkeo\arkeo.exe" --view "%1""#)
        );
    }
}

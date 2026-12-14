//! A drive of its own, on Windows: where Google Drive for desktop shows
//! what it streams (`G:`). Nothing about a file on such a drive says that
//! its contents are elsewhere, so the drive is what has to be recognised:
//! by the label of its volume, and by Google Drive's settings, which name
//! the place.
//!
//! Google Drive itself is not to be had in a test, and its label is one
//! that no disk can be given ("Google Drive" is longer than the labels of
//! FAT32 are). So this test makes a disk in a file, formats it as Google
//! Drive's volume says it is formatted, and writes into the settings what
//! Google Drive writes there. What has to hold: before the settings name
//! the drive, it is a disk like any other; from then on its files are
//! kept online — found by name, read only when asked for, one at a time
//! through a copy, and none of it left behind.
//!
//! Making a disk takes an administrator, and the settings are those of
//! whoever runs the test, so it only runs where
//! `ANYTHING_TEST_CLOUD_DRIVE` is set, and never where Google Drive has
//! settings already.
#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_anything-cli");
const SETTINGS_KEY: &str = r"HKCU\Software\Google\DriveFS";
const SETTINGS_VALUE: &str = "PerAccountPreferences";

fn step(what: &str) {
    use std::io::Write;
    let _ = writeln!(std::io::stderr(), "[cloud drive] {what}");
}

fn said(output: &Output) -> String {
    format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// Run `diskpart` with these lines.
fn diskpart(dir: &Path, lines: &[String]) -> Result<String, String> {
    let script = dir.join("diskpart.txt");
    std::fs::write(&script, lines.join("\r\n") + "\r\n").unwrap();
    let output = Command::new("diskpart")
        .arg("/s")
        .arg(&script)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("diskpart cannot be run: {e}"))?;
    let text = said(&output);
    if output.status.success() {
        Ok(text)
    } else {
        Err(format!("diskpart failed ({}):\n{text}", output.status))
    }
}

fn reg(args: &[&str]) -> Output {
    Command::new("reg")
        .args(args)
        .stdin(Stdio::null())
        .output()
        .expect("reg cannot be run")
}

/// The disk in a file, and the settings that name it: both are gone when
/// this goes.
struct Drive {
    tmp: tempfile::TempDir,
    image: PathBuf,
    letter: char,
    /// The key of the settings was made by this test.
    made_key: bool,
    named: bool,
}

impl Drive {
    fn make() -> Drive {
        let tmp = tempfile::tempdir().unwrap();
        // Written the long way, and without the `\\?\` that Windows puts
        // in front: the disk is detached by the name it was attached
        // under.
        let base = tmp.path().canonicalize().unwrap();
        let base = base.to_str().unwrap();
        let image = Path::new(base.strip_prefix(r"\\?\").unwrap_or(base)).join("drive.vhd");
        let letter = ('D'..='Z')
            .rev()
            .find(|letter| !Path::new(&format!("{letter}:\\")).exists())
            .expect("a drive letter that is free");
        let made = diskpart(
            tmp.path(),
            &[
                format!(
                    "create vdisk file=\"{}\" maximum=128 type=expandable",
                    image.display()
                ),
                format!("select vdisk file=\"{}\"", image.display()),
                "attach vdisk".to_string(),
                "create partition primary".to_string(),
                "format fs=fat32 quick label=STREAMED".to_string(),
                format!("assign letter={letter}"),
            ],
        );
        let drive = Drive {
            tmp,
            image,
            letter,
            made_key: !reg(&["query", SETTINGS_KEY]).status.success(),
            named: false,
        };
        if let Err(why) = made {
            panic!("no disk to stand for a cloud drive: {why}");
        }
        step(&format!("a FAT32 disk in a file is drive {letter}:"));
        drive
    }

    fn root(&self) -> String {
        format!("{}:\\", self.letter)
    }

    /// Write into Google Drive's settings that it streams to this drive.
    fn name_in_settings(&mut self) {
        let settings = format!(
            r#"{{"per_account_preferences":[{{"key":"104857600000000000000","value":{{"mount_point_path":"{}"}}}}]}}"#,
            self.letter
        );
        let added = reg(&[
            "add",
            SETTINGS_KEY,
            "/v",
            SETTINGS_VALUE,
            "/t",
            "REG_SZ",
            "/d",
            &settings,
            "/f",
        ]);
        assert!(added.status.success(), "{}", said(&added));
        self.named = true;
        let read = reg(&["query", SETTINGS_KEY, "/v", SETTINGS_VALUE]);
        step(&format!("the settings say: {}", said(&read).trim()));
        assert!(said(&read).contains("mount_point_path"), "{}", said(&read));
    }
}

impl Drop for Drive {
    fn drop(&mut self) {
        if self.named {
            if self.made_key {
                reg(&["delete", SETTINGS_KEY, "/f"]);
            } else {
                reg(&["delete", SETTINGS_KEY, "/v", SETTINGS_VALUE, "/f"]);
            }
        }
        let detached = diskpart(
            self.tmp.path(),
            &[
                format!("select vdisk file=\"{}\"", self.image.display()),
                "detach vdisk".to_string(),
            ],
        );
        let detached = detached.or_else(|why| {
            // Another way to the same end.
            let command = format!("Dismount-DiskImage -ImagePath '{}'", self.image.display());
            let output = Command::new("powershell")
                .args(["-NoProfile", "-NonInteractive", "-Command", &command])
                .stdin(Stdio::null())
                .output()
                .map_err(|e| format!("{why}\npowershell cannot be run: {e}"))?;
            if output.status.success() {
                Ok(String::new())
            } else {
                Err(format!("{why}\n{}", said(&output)))
            }
        });
        step(&match detached {
            Ok(_) => "the disk is detached".to_string(),
            Err(why) => format!("the disk is still attached: {why}"),
        });
    }
}

/// An index of its own.
struct Index {
    data: PathBuf,
}

impl Index {
    fn run(&self, args: &[&str]) -> Output {
        step(&format!("anything-cli {}", args.join(" ")));
        Command::new(BIN)
            .arg("--data-dir")
            .arg(&self.data)
            .arg("-vv")
            .args(args)
            .stdin(Stdio::null())
            .output()
            .expect("failed to run anything-cli")
    }

    fn ok(&self, args: &[&str]) -> (String, String) {
        let output = self.run(args);
        let out = String::from_utf8_lossy(&output.stdout).into_owned();
        let err = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(
            output.status.success(),
            "anything-cli {args:?} failed ({}):\n{out}\n{err}",
            output.status,
        );
        (out, err)
    }

    /// File names found by a search.
    fn names(&self, query: &str) -> Vec<String> {
        let output = self.run(&["search", "--paths-only", "--limit", "0", query]);
        let code = output.status.code();
        assert!(
            code == Some(0) || code == Some(1),
            "search {query} failed: {}",
            said(&output)
        );
        let mut names: Vec<String> = String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(|line| {
                Path::new(line)
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        names
    }
}

#[test]
fn the_files_of_a_drive_that_google_drive_streams_to_are_kept_online() {
    if std::env::var_os("ANYTHING_TEST_CLOUD_DRIVE").is_none_or(|value| value.is_empty()) {
        eprintln!("skipped: ANYTHING_TEST_CLOUD_DRIVE is not set");
        return;
    }
    let settings = reg(&["query", SETTINGS_KEY, "/v", SETTINGS_VALUE]);
    assert!(
        !settings.status.success(),
        "Google Drive has settings on this computer, which this test would write over:\n{}",
        said(&settings)
    );
    let mut drive = Drive::make();
    let root = drive.root();
    // As Google Drive lays it out.
    let mine = Path::new(&root).join("My Drive");
    std::fs::create_dir_all(mine.join("Projects")).unwrap();
    let report = mine.join("report.txt");
    let notes = mine.join("Projects").join("notes.txt");
    std::fs::write(&report, "the wombat objected to the budget\n").unwrap();
    std::fs::write(&notes, "the numbat abstained from it\n").unwrap();

    // Nobody says that the drive is cloud storage: a disk like any other,
    // read as it is listed.
    let plain = Index {
        data: drive.tmp.path().join("plain"),
    };
    plain.ok(&["index", &root]);
    assert_eq!(plain.names("wombat"), ["report.txt"]);
    let (json, _) = plain.ok(&["search", "--json", "report.txt"]);
    assert!(json.contains(r#""online":false"#), "{json}");

    // Google Drive says that it streams to it.
    drive.name_in_settings();
    let index = Index {
        data: drive.tmp.path().join("streamed"),
    };
    let (_, log) = index.ok(&["index", &root]);
    assert_eq!(index.names("report"), ["report.txt"], "{log}");
    assert_eq!(index.names("notes"), ["notes.txt"], "{log}");
    let (json, _) = index.ok(&["search", "--json", "report.txt"]);
    assert!(json.contains(r#""online":true"#), "{json}\n{log}");
    // Found by name, and not read: reading is what downloads.
    assert!(index.names("wombat").is_empty(), "{log}");
    assert!(index.names("numbat").is_empty(), "{log}");
    let (status, _) = index.ok(&["cloud"]);
    assert!(
        status.contains("2 files, contents of 2 not read"),
        "{status}"
    );
    assert!(
        status.contains(&format!("Google Drive: {root}")),
        "{status}"
    );
    assert!(!status.contains("not indexed"), "{status}");

    // Read when that is asked for, through a copy that does not stay.
    let (summary, log) = index.ok(&["cloud", "on"]);
    let told = format!("{summary}\n{log}");
    assert_eq!(index.names("wombat"), ["report.txt"], "{told}");
    assert_eq!(index.names("numbat"), ["notes.txt"], "{told}");
    assert!(
        summary.contains("2 files that are kept online were fetched"),
        "{told}"
    );
    assert!(!told.contains("warning"), "{told}");
    let copies = index.data.join("data").join("fetched");
    let left: Vec<_> = std::fs::read_dir(&copies)
        .map(|entries| entries.flatten().map(|entry| entry.file_name()).collect())
        .unwrap_or_default();
    assert!(left.is_empty(), "{left:?}");
    // The files are what they were, and still count as kept online: what
    // Google Drive keeps of them on the computer is its own business.
    assert_eq!(
        std::fs::read_to_string(&report).unwrap(),
        "the wombat objected to the budget\n"
    );
    let (json, _) = index.ok(&["search", "--json", "report.txt"]);
    assert!(json.contains(r#""online":true"#), "{json}");

    // Another look: nothing is read twice.
    let (summary, _) = index.ok(&["index"]);
    assert!(!summary.contains("were fetched"), "{summary}");
    let (status, _) = index.ok(&["cloud"]);
    assert!(
        status.contains("2 files, contents of 0 not read"),
        "{status}"
    );
    assert_eq!(index.names("wombat"), ["report.txt"]);
}

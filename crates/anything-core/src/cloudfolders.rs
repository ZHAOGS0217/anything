//! Where cloud storage keeps its folders on this computer, so that they
//! can be offered to be indexed.
//!
//! This matters most on a Mac, where the folders of OneDrive, Google
//! Drive, Dropbox and the others are in `~/Library/CloudStorage`, and
//! iCloud Drive in `~/Library/Mobile Documents`: inside a folder that is
//! hidden, so that indexing the home folder does not reach them. On
//! Windows they are in the home folder as a rule (and Google Drive is a
//! drive of its own); on Linux they are wherever somebody mounted them.
//!
//! Nothing here asks a provider anything: folders are looked for where
//! the providers are known to put them, and a drive of its own is told
//! by what the system says of the volume ([`stream_volume_name`]) and by
//! where its program has written down that it mounts it
//! ([`mount_points`]).

use std::path::{Path, PathBuf};

/// A folder of cloud storage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CloudFolder {
    /// For people: "OneDrive", "Google Drive (me@example.com)".
    pub name: String,
    pub path: PathBuf,
}

/// The folders of cloud storage that are on this computer now.
pub fn folders() -> Vec<CloudFolder> {
    let mut found = Vec::new();
    let home = directories::UserDirs::new().map(|dirs| dirs.home_dir().to_path_buf());
    #[cfg(target_os = "macos")]
    if let Some(home) = &home {
        found.extend(on_a_mac(home));
    }
    #[cfg(windows)]
    {
        let variable = |name: &str| std::env::var_os(name).map(PathBuf::from);
        found.extend(on_windows(home.as_deref(), &variable, &stream_drives()));
    }
    #[cfg(target_os = "linux")]
    {
        let mounts = std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
        found.extend(on_linux(home.as_deref(), &mounts));
    }
    #[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
    let _ = home;
    distinct(found)
}

/// Each folder once, by the first name it was found under.
fn distinct(found: Vec<CloudFolder>) -> Vec<CloudFolder> {
    let mut out: Vec<CloudFolder> = Vec::new();
    for folder in found {
        if !out.iter().any(|known| known.path == folder.path) {
            out.push(folder);
        }
    }
    out
}

fn folder(name: impl Into<String>, path: PathBuf) -> Option<CloudFolder> {
    path.is_dir().then(|| CloudFolder {
        name: name.into(),
        path,
    })
}

/// The name of a provider as its folder spells it, for people.
#[cfg(any(target_os = "macos", test))]
fn provider_name(spelt: &str) -> String {
    match spelt {
        "GoogleDrive" => "Google Drive".into(),
        "ProtonDrive" => "Proton Drive".into(),
        "SynologyDrive" => "Synology Drive".into(),
        "iCloudDrive" => "iCloud Drive".into(),
        other => other.into(),
    }
}

/// `~/Library/CloudStorage` holds a folder for every account of every
/// provider that goes through the system ("OneDrive-Personal",
/// "GoogleDrive-me@example.com", "Dropbox"); iCloud Drive has a place of
/// its own.
#[cfg(any(target_os = "macos", test))]
fn on_a_mac(home: &Path) -> Vec<CloudFolder> {
    let mut found = Vec::new();
    found.extend(folder(
        "iCloud Drive",
        home.join("Library/Mobile Documents/com~apple~CloudDocs"),
    ));
    let mut accounts: Vec<(String, PathBuf)> = std::fs::read_dir(home.join("Library/CloudStorage"))
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|entry| {
                    let name = entry.file_name().to_str()?.to_string();
                    (!name.starts_with('.')).then(|| (name, entry.path()))
                })
                .collect()
        })
        .unwrap_or_default();
    accounts.sort();
    for (spelt, path) in accounts {
        let name = match spelt.split_once('-') {
            Some((provider, account)) => format!("{} ({account})", provider_name(provider)),
            None => provider_name(&spelt),
        };
        found.extend(folder(name, path));
    }
    found
}

/// OneDrive says where it is in the environment; the others are in the
/// home folder under their names, and Google Drive is, unless it was told
/// to mirror, a drive of its own (`drives`, see [`stream_drives`]).
#[cfg(any(windows, test))]
fn on_windows(
    home: Option<&Path>,
    variable: &dyn Fn(&str) -> Option<PathBuf>,
    drives: &[CloudFolder],
) -> Vec<CloudFolder> {
    let mut found = Vec::new();
    for name in ["OneDriveConsumer", "OneDriveCommercial", "OneDrive"] {
        if let Some(path) = variable(name) {
            // "OneDrive", or "OneDrive - Contoso" for the one of an
            // organisation.
            let label = path
                .file_name()
                .and_then(|name| name.to_str())
                .filter(|name| name.starts_with("OneDrive"))
                .unwrap_or("OneDrive")
                .to_string();
            found.extend(folder(label, path));
        }
    }
    for drive in drives {
        found.extend(folder(drive.name.clone(), drive.path.clone()));
    }
    if let Some(home) = home {
        for (name, place) in [
            ("Google Drive", "My Drive"),
            ("Google Drive", "Google Drive"),
            ("Dropbox", "Dropbox"),
            ("iCloud Drive", "iCloudDrive"),
            ("Box", "Box"),
            ("pCloud Drive", "pCloudDrive"),
        ] {
            found.extend(folder(name, home.join(place)));
        }
    }
    found
}

/// Is a volume with this label and file system the drive that Google
/// Drive for desktop shows what it streams on, and what is it called for
/// people?
///
/// Nothing about a file on that drive says that its contents are
/// elsewhere: no attribute, no placeholder. The volume is all there is to
/// go by, and Google Drive makes it look like a disk of the computer with
/// a FAT32 file system, labelled "Google Drive" — "me@example.com - Google
/// Drive" for each account where there are several, and "Google Drive
/// File Stream" in the versions of years ago. (What is in it is no help:
/// "My Drive" is "Meine Ablage" in German.)
#[cfg(any(windows, test))]
pub(crate) fn stream_volume_name(label: &str, file_system: &str) -> Option<String> {
    const PLAIN: &str = "Google Drive";
    const SEVERAL: &str = " - Google Drive";
    if !file_system.eq_ignore_ascii_case("FAT32") {
        return None;
    }
    let label = label.trim();
    if label.eq_ignore_ascii_case(PLAIN) || label.eq_ignore_ascii_case("Google Drive File Stream") {
        return Some(PLAIN.to_string());
    }
    let split = label.len().checked_sub(SEVERAL.len())?;
    let (account, rest) = (label.get(..split)?, label.get(split..)?);
    (rest.eq_ignore_ascii_case(SEVERAL) && !account.trim().is_empty())
        .then(|| format!("{PLAIN} ({})", account.trim()))
}

/// Where Google Drive for desktop mounts what it streams, as its settings
/// say (the value `PerAccountPreferences` under
/// `HKCU\Software\Google\DriveFS`): one place for each account, a drive
/// letter by itself ("G") or the path of a folder.
///
/// `{"per_account_preferences":[{"key":"1234","value":{"mount_point_path":"G"}}]}`
#[cfg(any(windows, test))]
pub(crate) fn mount_points(preferences: &str) -> Vec<String> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(preferences) else {
        return Vec::new();
    };
    value["per_account_preferences"]
        .as_array()
        .map(|accounts| {
            accounts
                .iter()
                .filter_map(|account| account["value"]["mount_point_path"].as_str())
                .map(|path| path.trim().to_string())
                .filter(|path| !path.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// The folder a mount point of [`mount_points`] stands for: "G" and "G:"
/// are the drive `G:\`, anything else is the path of a folder.
#[cfg(any(windows, test))]
pub(crate) fn mount_root(mount: &str) -> Option<String> {
    let mount = mount.trim();
    let mut chars = mount.chars();
    let first = chars.next()?;
    let rest = chars.as_str();
    if first.is_ascii_alphabetic() && matches!(rest, "" | ":" | ":\\" | ":/") {
        return Some(format!("{}:\\", first.to_ascii_uppercase()));
    }
    // A folder, with the drive it is on.
    let absolute = first.is_ascii_alphabetic()
        && (rest.starts_with(":\\") || rest.starts_with(":/"))
        && rest.len() > 2;
    absolute.then(|| mount.trim_end_matches(['\\', '/']).replace('/', "\\"))
}

/// Is `path` the folder `root` of a drive of its own, or something in
/// it? As Windows writes paths: with either separator, the way the
/// program was given them or with `\\?\` in front, and whatever the case
/// of the letters (of those of the alphabet of English, which is what
/// drive letters are).
#[cfg(any(windows, test))]
pub(crate) fn is_within_drive(path: &str, root: &str) -> bool {
    let path = path.strip_prefix(r"\\?\").unwrap_or(path).as_bytes();
    let root = root.as_bytes();
    let root = match root {
        [start @ .., b'\\' | b'/'] => start,
        whole => whole,
    };
    let same = |a: &u8, b: &u8| {
        a.eq_ignore_ascii_case(b) || (matches!(a, b'\\' | b'/') && matches!(b, b'\\' | b'/'))
    };
    path.len() >= root.len()
        && path.iter().zip(root).all(|(a, b)| same(a, b))
        && matches!(path.get(root.len()), None | Some(b'\\' | b'/'))
}

/// The bit of the drive letter a path begins with, as Windows counts the
/// drives there are: 1 for `A:`, 2 for `B:`, 4 for `C:`.
#[cfg(any(windows, test))]
pub(crate) fn drive_bit(path: &str) -> Option<u32> {
    let path = path.strip_prefix(r"\\?\").unwrap_or(path).as_bytes();
    match path {
        [letter, b':', ..] if letter.is_ascii_alphabetic() => {
            Some(1 << (letter.to_ascii_uppercase() - b'A'))
        }
        _ => None,
    }
}

/// The drives that cloud storage shows what it streams on: Google Drive
/// for desktop, whose drive is told by its label, and whatever place its
/// settings name (which is where a drive with a label of another kind, or
/// one that is mounted as a folder, is found).
#[cfg(windows)]
pub(crate) fn stream_drives() -> Vec<CloudFolder> {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    use windows_sys::Win32::System::Diagnostics::Debug::{
        GetThreadErrorMode, SetThreadErrorMode, SEM_FAILCRITICALERRORS,
    };
    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;
    const DRIVE_RAMDISK: u32 = 6;

    /// While this is there, a reader with nothing in it is an error, and
    /// not a question to the person at the computer.
    struct Quietly(u32);
    impl Drop for Quietly {
        fn drop(&mut self) {
            // SAFETY: the mode this thread had before.
            unsafe { SetThreadErrorMode(self.0, std::ptr::null_mut()) };
        }
    }
    // SAFETY: about this thread only, and a place for the mode it had.
    let _quietly = unsafe {
        let mut before = GetThreadErrorMode();
        SetThreadErrorMode(before | SEM_FAILCRITICALERRORS, &mut before);
        Quietly(before)
    };

    let mut found = Vec::new();
    // SAFETY: no arguments.
    let present = unsafe { GetLogicalDrives() };
    // Not A: and B:, and not what would have to be waited for: a network
    // drive whose server is away. (Google Drive shows its drive as a disk
    // of the computer.)
    for letter in b'C'..=b'Z' {
        if present & (1 << (letter - b'A')) == 0 {
            continue;
        }
        let root = format!("{}:\\", letter as char);
        let wide: Vec<u16> = root.encode_utf16().chain(Some(0)).collect();
        // SAFETY: a NUL-terminated string.
        let kind = unsafe { GetDriveTypeW(wide.as_ptr()) };
        if !matches!(kind, DRIVE_REMOVABLE | DRIVE_FIXED | DRIVE_RAMDISK) {
            continue;
        }
        let name = volume_of(&root).and_then(|(label, system)| stream_volume_name(&label, &system));
        if let Some(name) = name {
            found.push(CloudFolder {
                name,
                path: PathBuf::from(root),
            });
        }
    }
    // What the settings name, whatever Windows takes the drive for, as
    // long as something of the kind is there.
    for root in drive_settings()
        .iter()
        .flat_map(|preferences| mount_points(preferences))
        .filter_map(|mount| mount_root(&mount))
    {
        let known = found.iter().any(|drive| {
            drive
                .path
                .to_str()
                .is_some_and(|path| is_within_drive(&root, path))
        });
        let volume = format!("{}\\", root.trim_end_matches('\\'));
        let streams =
            volume_of(&volume).is_some_and(|(_, system)| system.eq_ignore_ascii_case("FAT32"));
        if !known && streams {
            found.push(CloudFolder {
                name: "Google Drive".to_string(),
                path: PathBuf::from(root),
            });
        }
    }
    found
}

/// The label and the file system of the volume whose root (or the folder
/// it is mounted as) is `root`, which ends with a backslash.
#[cfg(windows)]
fn volume_of(root: &str) -> Option<(String, String)> {
    use windows_sys::Win32::Storage::FileSystem::GetVolumeInformationW;
    let root: Vec<u16> = root.encode_utf16().chain(Some(0)).collect();
    let mut label = [0u16; 262];
    let mut system = [0u16; 262];
    // SAFETY: a NUL-terminated path, and two buffers of the lengths that
    // are told; nothing else is asked for.
    let known = unsafe {
        GetVolumeInformationW(
            root.as_ptr(),
            label.as_mut_ptr(),
            label.len() as u32,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            system.as_mut_ptr(),
            system.len() as u32,
        )
    };
    let text = |units: &[u16]| {
        let length = units.iter().position(|&unit| unit == 0).unwrap_or(0);
        String::from_utf16_lossy(&units[..length])
    };
    (known != 0).then(|| (text(&label), text(&system)))
}

/// What Google Drive for desktop has written down about its accounts, if
/// it is installed for this user.
#[cfg(windows)]
fn drive_settings() -> Option<String> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
    let key: Vec<u16> = "Software\\Google\\DriveFS\0".encode_utf16().collect();
    let value: Vec<u16> = "PerAccountPreferences\0".encode_utf16().collect();
    let mut bytes = 0u32;
    // SAFETY: NUL-terminated names; without a buffer, the size is told.
    let sized = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut bytes,
        )
    };
    // A megabyte of settings is none of Google Drive's.
    if sized != 0 || bytes == 0 || bytes > 1 << 20 {
        return None;
    }
    let mut text = vec![0u16; (bytes as usize).div_ceil(2)];
    let mut bytes = (text.len() * 2) as u32;
    // SAFETY: as above, with a buffer of the size that is told.
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            text.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if read != 0 {
        return None;
    }
    let length = text
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(text.len());
    Some(String::from_utf16_lossy(&text[..length]))
}

/// Cloud drives that are mounted, and the folders of the clients that
/// keep everything on the disk.
#[cfg(any(target_os = "linux", test))]
fn on_linux(home: Option<&Path>, mountinfo: &str) -> Vec<CloudFolder> {
    let mut found = Vec::new();
    for (kind, point) in cloud_mounts(mountinfo) {
        // What the desktop mounts for itself is a folder of folders that
        // come and go.
        if kind == "fuse.gvfsd-fuse" || kind == "fuse.kio-fuse" {
            continue;
        }
        let program = kind.strip_prefix("fuse.").unwrap_or(&kind);
        let name = match point.file_name().and_then(|name| name.to_str()) {
            Some(name) => format!("{name} ({program})"),
            None => program.to_string(),
        };
        found.extend(folder(name, point));
    }
    if let Some(home) = home {
        for name in ["Dropbox", "OneDrive"] {
            found.extend(folder(name, home.join(name)));
        }
    }
    found
}

/// File systems that show a cloud drive, by the type the list of mounts
/// gives them. Network drives of the ordinary kind (NFS, SMB, SSHFS) are
/// not among them: they are read like local ones, as they always were.
#[cfg(any(target_os = "linux", test))]
pub(crate) const CLOUD_TYPES: &[&str] = &[
    "fuse.rclone",
    "fuse.onedriver",
    "fuse.google-drive-ocamlfuse",
    "fuse.gdfuse",
    "fuse.gcsfuse",
    "fuse.s3fs",
    "fuse.goofys",
    "fuse.mount-s3",
    "fuse.blobfuse",
    "fuse.blobfuse2",
    "fuse.dbxfs",
    "fuse.pcloud.fs",
    "fuse.kio-fuse",
    "fuse.gvfsd-fuse",
];

/// One line of the list of mounts (`/proc/self/mountinfo`), if it is the
/// line of a cloud drive: its device as "major:minor", its type, and
/// where it is mounted.
///
/// "36 35 0:52 / /mnt/My\040Drive rw,nosuid - fuse.rclone remote: rw"
#[cfg(any(target_os = "linux", test))]
pub(crate) fn cloud_mount(line: &str) -> Option<(&str, &str, PathBuf)> {
    let (before, after) = line.split_once(" - ")?;
    let kind = after.split(' ').next()?;
    let known = CLOUD_TYPES
        .iter()
        .find(|known| kind.eq_ignore_ascii_case(known))?;
    let mut fields = before.split(' ');
    let device = fields.nth(2)?;
    let point = fields.nth(1)?;
    Some((device, known, PathBuf::from(unescaped(point))))
}

/// The types and mount points of the cloud drives in a list of mounts.
#[cfg(any(target_os = "linux", test))]
fn cloud_mounts(mountinfo: &str) -> Vec<(String, PathBuf)> {
    mountinfo
        .lines()
        .filter_map(cloud_mount)
        .map(|(_, kind, point)| (kind.to_string(), point))
        .collect()
}

/// The list of mounts writes a space as `\040`, and a few more characters
/// likewise.
#[cfg(any(target_os = "linux", test))]
fn unescaped(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let octal = bytes.get(at + 1..at + 4).filter(|digits| {
            bytes[at] == b'\\' && digits.iter().all(|digit| (b'0'..=b'7').contains(digit))
        });
        match octal {
            Some(digits) => {
                let value = digits
                    .iter()
                    .fold(0u32, |value, digit| value * 8 + u32::from(digit - b'0'));
                out.push(value as u8);
                at += 4;
            }
            None => {
                out.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(found: &[CloudFolder]) -> Vec<&str> {
        found.iter().map(|folder| folder.name.as_str()).collect()
    }

    #[test]
    fn the_folders_of_a_mac() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        assert!(on_a_mac(home).is_empty());

        let storage = home.join("Library/CloudStorage");
        for name in [
            "OneDrive-Personal",
            "GoogleDrive-me@example.com",
            "Dropbox",
            "Box-Box",
            ".hidden",
        ] {
            std::fs::create_dir_all(storage.join(name)).unwrap();
        }
        // Not a folder: not offered.
        std::fs::write(storage.join("ProtonDrive-note"), "").unwrap();
        std::fs::create_dir_all(home.join("Library/Mobile Documents/com~apple~CloudDocs")).unwrap();
        let found = on_a_mac(home);
        assert_eq!(
            names(&found),
            [
                "iCloud Drive",
                "Box (Box)",
                "Dropbox",
                "Google Drive (me@example.com)",
                "OneDrive (Personal)",
            ]
        );
        assert_eq!(found[3].path, storage.join("GoogleDrive-me@example.com"));
    }

    #[test]
    fn the_folders_of_windows() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("me");
        let personal = home.join("OneDrive");
        let work = home.join("OneDrive - Contoso");
        let drive = tmp.path().join("g");
        let other = tmp.path().join("d");
        for dir in [&personal, &work, &drive.join("My Drive"), &other] {
            std::fs::create_dir_all(dir).unwrap();
        }
        std::fs::create_dir_all(home.join("Dropbox")).unwrap();
        let variable = |name: &str| match name {
            "OneDrive" | "OneDriveConsumer" => Some(personal.clone()),
            "OneDriveCommercial" => Some(work.clone()),
            _ => None,
        };
        let streamed = CloudFolder {
            name: "Google Drive (me@example.com)".into(),
            path: drive.clone(),
        };
        let unplugged = CloudFolder {
            name: "Google Drive".into(),
            path: tmp.path().join("h"),
        };
        let found = distinct(on_windows(Some(&home), &variable, &[streamed, unplugged]));
        assert_eq!(
            names(&found),
            [
                "OneDrive",
                "OneDrive - Contoso",
                "Google Drive (me@example.com)",
                "Dropbox"
            ]
        );
        assert_eq!(found[2].path, drive);

        // A variable that names a folder which is not there.
        let gone = |_: &str| Some(tmp.path().join("nowhere"));
        assert!(on_windows(None, &gone, &[]).is_empty());
    }

    #[test]
    fn the_drive_of_google_drive_is_told_by_its_volume() {
        let name = |label: &str, system: &str| stream_volume_name(label, system);
        assert_eq!(
            name("Google Drive", "FAT32").as_deref(),
            Some("Google Drive")
        );
        assert_eq!(
            name("google drive ", "fat32").as_deref(),
            Some("Google Drive")
        );
        assert_eq!(
            name("Google Drive File Stream", "FAT32").as_deref(),
            Some("Google Drive")
        );
        // One drive for each account, where there are several.
        assert_eq!(
            name("me@example.com - Google Drive", "FAT32").as_deref(),
            Some("Google Drive (me@example.com)")
        );
        assert_eq!(
            name("Zoë@example.com - Google Drive", "FAT32").as_deref(),
            Some("Google Drive (Zoë@example.com)")
        );
        // A folder that Google Drive mirrors is on a disk like any other,
        // and so is a disk that somebody gave the name.
        assert_eq!(name("Google Drive", "NTFS"), None);
        assert_eq!(name("Google Drive", "exFAT"), None);
        assert_eq!(name("STICK", "FAT32"), None);
        assert_eq!(name("", "FAT32"), None);
        assert_eq!(name(" - Google Drive", "FAT32"), None);
        assert_eq!(name("My Google Drive", "FAT32"), None);
        assert_eq!(name("é", "FAT32"), None);
    }

    #[test]
    fn where_google_drive_says_it_mounts() {
        let settings = r#"{"per_account_preferences":[
            {"key":"1234","value":{"mount_point_path":"G"}},
            {"key":"5678","value":{"mount_point_path":"C:\\Users\\me\\Drive\\"}},
            {"key":"9","value":{"mount_point_path":" "}},
            {"key":"10","value":{}},
            {"key":"11"}]}"#;
        assert_eq!(mount_points(settings), ["G", r"C:\Users\me\Drive\"]);
        assert!(mount_points("").is_empty());
        assert!(mount_points("{}").is_empty());
        assert!(mount_points(r#"{"per_account_preferences":7}"#).is_empty());
        assert!(mount_points("not what was expected").is_empty());

        assert_eq!(mount_root("G").as_deref(), Some(r"G:\"));
        assert_eq!(mount_root("g:").as_deref(), Some(r"G:\"));
        assert_eq!(mount_root(r"H:\").as_deref(), Some(r"H:\"));
        assert_eq!(
            mount_root(r"C:\Users\me\Drive\").as_deref(),
            Some(r"C:\Users\me\Drive")
        );
        assert_eq!(
            mount_root("C:/Users/me/Drive").as_deref(),
            Some(r"C:\Users\me\Drive")
        );
        assert_eq!(mount_root(""), None);
        assert_eq!(mount_root("Drive"), None);
        assert_eq!(mount_root(r"\\server\share"), None);
        assert_eq!(mount_root("ä"), None);
    }

    #[test]
    fn what_is_on_a_drive_of_its_own() {
        assert!(is_within_drive(r"G:\", r"G:\"));
        assert!(is_within_drive("G:", r"G:\"));
        assert!(is_within_drive(r"G:\My Drive\Reports\2024.xlsx", r"G:\"));
        assert!(is_within_drive(r"g:\Meine Ablage\Bericht.docx", r"G:\"));
        assert!(is_within_drive("G:/My Drive/a.txt", r"G:\"));
        assert!(is_within_drive(r"\\?\G:\My Drive\a.txt", r"G:\"));
        assert!(!is_within_drive(r"C:\Users\me\a.txt", r"G:\"));
        assert!(!is_within_drive(r"C:\G:\a.txt", r"G:\"));
        assert!(!is_within_drive("", r"G:\"));
        assert!(!is_within_drive("G", r"G:\"));
        assert_eq!(drive_bit(r"A:\"), Some(1));
        assert_eq!(drive_bit(r"g:\My Drive"), Some(1 << 6));
        assert_eq!(drive_bit(r"\\?\Z:\a"), Some(1 << 25));
        assert_eq!(drive_bit(r"\\server\share\a"), None);
        assert_eq!(drive_bit("G"), None);
        assert_eq!(drive_bit("ä:"), None);
        // Mounted as a folder.
        let folder = r"C:\Users\me\Drive";
        assert!(is_within_drive(r"C:\Users\me\Drive", folder));
        assert!(is_within_drive(r"c:\users\ME\drive\My Drive\a.txt", folder));
        assert!(!is_within_drive(r"C:\Users\me\Drive2\a.txt", folder));
        assert!(!is_within_drive(r"C:\Users\me", folder));
        assert!(!is_within_drive(r"C:\Users\me\Drivé", folder));
    }

    #[test]
    fn the_mounts_of_linux() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("me");
        let drive = home.join("My Drive");
        std::fs::create_dir_all(&drive).unwrap();
        std::fs::create_dir_all(home.join("Dropbox")).unwrap();
        let spelt = drive.to_str().unwrap().replace(' ', "\\040");
        let mounts = format!(
            "28 1 259:2 / / rw,relatime shared:1 - ext4 /dev/nvme0n1p2 rw\n\
             512 28 0:52 / {spelt} rw,nosuid,nodev shared:290 - fuse.rclone gdrive: rw\n\
             513 28 0:53 / /nowhere/at/all rw shared:291 - fuse.onedriver onedriver rw\n\
             514 28 0:54 / {home} rw shared:292 - fuse.sshfs me@server: rw\n\
             515 28 0:55 / {home} rw shared:293 - fuse.gvfsd-fuse gvfsd-fuse rw\n",
            home = home.display()
        );
        let found = on_linux(Some(&home), &mounts);
        assert_eq!(names(&found), ["My Drive (rclone)", "Dropbox"]);
        assert_eq!(found[0].path, drive);
        assert!(on_linux(None, "").is_empty());
    }

    #[test]
    fn lines_of_the_list_of_mounts() {
        let (device, kind, point) = cloud_mount(
            "512 28 0:52 / /home/me/My\\040Drive rw,nosuid shared:290 - fuse.rclone gdrive: rw",
        )
        .unwrap();
        assert_eq!((device, kind), ("0:52", "fuse.rclone"));
        assert_eq!(point, PathBuf::from("/home/me/My Drive"));
        assert!(cloud_mount("28 1 259:2 / / rw shared:1 - ext4 /dev/sda1 rw").is_none());
        assert!(cloud_mount("a line that is not one").is_none());
        assert_eq!(unescaped("a\\134b\\011c\\04"), "a\\b\tc\\04");
        assert_eq!(unescaped("Köln\\040Süd"), "Köln Süd");
    }

    #[test]
    fn what_is_on_this_computer_can_be_asked() {
        // Whatever it is: every folder that is offered is one.
        for found in folders() {
            assert!(found.path.is_dir(), "{found:?}");
            assert!(!found.name.is_empty());
        }
    }
}

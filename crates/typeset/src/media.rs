//! Videos and sounds: how long they are, and a still picture.

use std::{
    fs::{self, File},
    io::{self, Read as _, Seek as _, SeekFrom},
    path::Path,
    process::{Command, Stdio},
    thread,
    time::Duration,
};

use anyhow::{Context as _, Result, ensure};
use lofty::file::AudioFile as _;
use rustex_toolchain::on_path;

use crate::{latex::Cancel, process::run};

const PATIENCE: Duration = Duration::from_secs(20);
/// Wider ones are not needed on a page.
const WIDTH: u32 = 1920;
/// More parts than any real file has where this looks.
const MAX_PARTS: usize = 100_000;

/// What the file itself says. It may leave things out.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Info {
    pub length: Option<Duration>,
    pub size: Option<(u32, u32)>,
}

pub fn video_info(path: &Path) -> Info {
    let read = || -> io::Result<Info> {
        let mut file = File::open(path)?;
        let mut start = [0; 72];
        let count = file.read(&mut start)?;
        let start = &start[..count];
        if start.starts_with(b"RIFF") {
            Ok(avi(start))
        } else if start.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
            matroska(&mut file)
        } else {
            mp4(&mut file)
        }
    };
    read().unwrap_or_default()
}

pub fn sound_length(path: &Path) -> Option<Duration> {
    let length = lofty::read_from_path(path).ok()?.properties().duration();
    (!length.is_zero()).then_some(length)
}

/// Such as `1:02:05` or `0:07`.
pub fn clock(length: Duration) -> String {
    let seconds = length.as_secs_f64().round() as u64;
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// A picture from near the start, as PNG.
pub fn still(path: &Path, length: Option<Duration>) -> Result<Vec<u8>> {
    // A relative name could look like an option.
    let path = path.canonicalize()?;
    let folder = tempfile::tempdir()?;
    if let Some(ffmpeg) = on_path("ffmpeg") {
        let target = folder.path().join("still.png");
        // Many videos start in black.
        let at = length.map_or(0., |it| (it.as_secs_f64() / 10.).min(5.));
        let mut command = Command::new(ffmpeg);
        command
            // A list of other files can pretend to be a video.
            .args(["-v", "error", "-nostdin", "-protocol_whitelist", "file"])
            .args(["-ss", &format!("{at:.2}"), "-i"])
            .arg(&path)
            .args(["-map", "0:V:0", "-frames:v", "1", "-vf"])
            .arg(format!("scale='min({WIDTH},iw)':-2"))
            .arg(&target);
        finish(command, folder.path(), "ffmpeg")?;
        return fs::read(target).context("the video has no pictures");
    }
    ensure!(
        cfg!(target_os = "macos"),
        "a still picture needs ffmpeg, which is not installed"
    );
    let mut command = Command::new("/usr/bin/qlmanage");
    command
        .args(["-t", "-s", &WIDTH.to_string(), "-o"])
        .args([folder.path(), &path]);
    finish(command, folder.path(), "qlmanage")?;
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(".png");
    fs::read(folder.path().join(name)).context("macOS has no picture of it")
}

fn finish(mut command: Command, folder: &Path, name: &str) -> Result<()> {
    command
        .current_dir(folder)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let cancel = Cancel::default();
    let timer = cancel.clone();
    thread::spawn(move || {
        thread::sleep(PATIENCE);
        timer.cancel();
    });
    let is_done = run(&mut command, name, &cancel)?;
    let is_done = is_done.with_context(|| format!("{name} took too long"))?;
    ensure!(is_done, "{name} cannot read it");
    Ok(())
}

fn number(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0, |sum, it| sum << 8 | u64::from(*it))
}

fn bytes<const N: usize>(file: &mut File, at: u64) -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    file.seek(SeekFrom::Start(at))?;
    file.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn avi(start: &[u8]) -> Info {
    if start.get(24..28) != Some(b"avih") || start.len() < 72 {
        return Info::default();
    }
    let number = |at: usize| number(&[start[at + 3], start[at + 2], start[at + 1], start[at]]);
    let micros = number(32) * number(48);
    Info {
        length: (micros > 0).then(|| Duration::from_micros(micros)),
        size: Some((number(64) as u32, number(68) as u32)),
    }
}

/// Also MOV and M4V. Boxes with a size and a name, some with boxes inside.
fn mp4(file: &mut File) -> io::Result<Info> {
    let mut info = Info::default();
    let end = file.metadata()?.len();
    let (mut at, mut ends) = (0, vec![end]);
    for _ in 0..MAX_PARTS {
        while ends.last().is_some_and(|it| at + 8 > *it) {
            at = ends.pop().unwrap_or(end);
        }
        let Some(&end) = ends.last() else { break };
        let head: [u8; 8] = bytes(file, at)?;
        let (mut size, mut start) = (number(&head[..4]), at + 8);
        match size {
            0 => size = end - at,
            1 => {
                size = number(&bytes::<8>(file, start)?);
                start += 8;
            }
            _ => {}
        }
        if size < start - at {
            break;
        }
        let next = at.saturating_add(size).min(end);
        match &head[4..] {
            b"moov" | b"trak" => {
                ends.push(next);
                at = start;
                continue;
            }
            b"mvhd" => {
                let is_long = bytes::<1>(file, start)?[0] == 1;
                let (scale, length) = if is_long {
                    let part: [u8; 12] = bytes(file, start + 20)?;
                    (number(&part[..4]), number(&part[4..]))
                } else {
                    let part: [u8; 8] = bytes(file, start + 12)?;
                    (number(&part[..4]), number(&part[4..]))
                };
                info.length = seconds(length as f64 / scale as f64);
            }
            b"tkhd" if info.size.is_none() && next >= start + 44 => {
                // A matrix and then the size, with 16 bits after the point.
                let part: [u8; 44] = bytes(file, next - 44)?;
                let is_turned = number(&part[..4]) == 0;
                let [width, height] = [36, 40].map(|it| number(&part[it..it + 2]) as u32);
                if width > 0 && height > 0 {
                    info.size = Some(if is_turned {
                        (height, width)
                    } else {
                        (width, height)
                    });
                }
            }
            _ => {}
        }
        at = next;
    }
    Ok(info)
}

fn seconds(seconds: f64) -> Option<Duration> {
    let length = Duration::try_from_secs_f64(seconds).ok()?;
    (!length.is_zero()).then_some(length)
}

/// MKV and WebM. The number of zeros at the start of a number says how many
/// bytes it has.
fn matroska(file: &mut File) -> io::Result<Info> {
    let end = file.metadata()?.len();
    let mut info = Info::default();
    let (mut scale, mut length) = (1_000_000, 0.);
    let (mut width, mut height) = (0, 0);
    let mut at = 0;
    for _ in 0..MAX_PARTS {
        if at + 2 > end {
            break;
        }
        let mut head = [0; 12];
        file.seek(SeekFrom::Start(at))?;
        let count = (end - at).min(12) as usize;
        file.read_exact(&mut head[..count])?;
        let long = head[0].leading_zeros() as usize + 1;
        if long > 4 {
            break;
        }
        let id = number(&head[..long]);
        let more = head[long].leading_zeros() as usize + 1;
        if more > 8 {
            break;
        }
        let size = number(&head[long..long + more]) & !(1 << (7 * more));
        let start = at + (long + more) as u64;
        let value = |file: &mut File| -> io::Result<Vec<u8>> {
            let mut bytes = vec![0; size.min(8) as usize];
            file.seek(SeekFrom::Start(start))?;
            file.read_exact(&mut bytes)?;
            Ok(bytes)
        };
        match id {
            // Segment, Info, Tracks, TrackEntry and Video have others inside.
            0x1853_8067 | 0x1549_a966 | 0x1654_ae6b | 0xae | 0xe0 => {
                at = start;
                continue;
            }
            // The pictures begin, or everything is known.
            0x1f43_b675 => break,
            0x2a_d7b1 => scale = number(&value(file)?),
            0x4489 => {
                let bytes = value(file)?;
                length = if bytes.len() == 4 {
                    f64::from(f32::from_bits(number(&bytes) as u32))
                } else {
                    f64::from_bits(number(&bytes))
                };
            }
            0xb0 => width = number(&value(file)?) as u32,
            0xba => height = number(&value(file)?) as u32,
            _ => {}
        }
        at = start.saturating_add(size);
    }
    info.length = seconds(length * scale as f64 / 1e9);
    info.size = (width > 0 && height > 0).then_some((width, height));
    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_are_written_like_a_clock() {
        assert_eq!(clock(Duration::from_millis(6600)), "0:07");
        assert_eq!(clock(Duration::from_secs(3725)), "1:02:05");
    }

    #[test]
    fn damaged_files_say_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.mp4");
        for text in [
            &b""[..],
            b"RIFF",
            b"\x1a\x45\xdf\xa3\x00",
            b"\x1a\x45\xdf\xa3\xff",
            b"\0\0\0\x08moov\0\0\0\x09mvhd\0",
            b"\0\0\0\x01mdat\xff\xff\xff\xff\xff\xff\xff\xff",
            b"\0\0\0\x04free",
        ] {
            fs::write(&file, text).unwrap();
            assert_eq!(video_info(&file), Info::default());
        }
        assert_eq!(sound_length(&file), None);
    }

    #[test]
    #[ignore = "needs ffmpeg"]
    fn real_files_are_read() {
        let folder = tempfile::tempdir().unwrap();
        let make = |name: &str, arguments: &str| {
            let path = folder.path().join(name);
            let status = Command::new("ffmpeg")
                .args(["-v", "error", "-f", "lavfi", "-i"])
                .args(arguments.split(' '))
                .arg(&path)
                .status();
            assert!(status.unwrap().success(), "{name}");
            path
        };
        for name in ["a.mp4", "a.mov", "a.mkv", "a.webm", "a.avi"] {
            let path = make(name, "testsrc=s=320x180:d=3");
            let info = video_info(&path);
            let length = info.length.unwrap().as_secs_f64();
            assert!((2.9..3.2).contains(&length), "{name}: {length}");
            assert_eq!(info.size, Some((320, 180)), "{name}");
            assert!(still(&path, info.length).unwrap().starts_with(b"\x89PNG"));
        }
        for name in ["a.wav", "a.flac", "a.mp3", "a.ogg", "a.opus", "a.m4a"] {
            let length = sound_length(&make(name, "sine=d=3")).unwrap();
            assert!((2.9..3.2).contains(&length.as_secs_f64()), "{name}");
        }
    }
}

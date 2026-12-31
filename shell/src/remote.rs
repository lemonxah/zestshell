use crate::dialog::Confirmation;
use crate::launcher::Question;
use crate::papers::Wish;
use serde::{Deserialize, Serialize};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::Duration;
use zestshell_common::shell;

const PATIENCE: Duration = Duration::from_millis(500);
const LONGEST: u64 = 16 << 20;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Request {
    Words(Vec<String>),
    Ask(Question),
    Confirm(Confirmation),
    Wallpaper(Wish),
}

pub fn path() -> PathBuf {
    shell::socket()
}

pub fn listen() -> Result<UnixListener, String> {
    let path = path();
    if UnixStream::connect(&path).is_ok() {
        return Err("it is already running".into());
    }
    let _ = std::fs::remove_file(&path);
    let listener =
        UnixListener::bind(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    listener
        .set_nonblocking(true)
        .map_err(|error| error.to_string())?;
    Ok(listener)
}

pub fn receive(stream: &UnixStream) -> io::Result<Request> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(PATIENCE))?;
    stream.set_write_timeout(Some(PATIENCE))?;
    let mut line = String::new();
    BufReader::new(stream.take(LONGEST)).read_line(&mut line)?;
    serde_json::from_str(&line).map_err(io::Error::from)
}

pub fn send(request: &Request) -> Result<String, String> {
    shell::send(request)
}

pub fn tell(words: &[&str]) -> Result<String, String> {
    shell::tell(words)
}

pub fn quit() -> bool {
    let text = serde_json::to_string(&Request::Words(vec!["quit".into()])).unwrap_or_default();
    let ask = |mut stream: UnixStream| {
        stream.set_read_timeout(Some(PATIENCE))?;
        stream.set_write_timeout(Some(PATIENCE))?;
        stream.write_all(format!("{text}\n").as_bytes())?;
        stream.read(&mut [0])
    };
    UnixStream::connect(path()).and_then(ask).is_ok()
}

pub fn choose_wallpaper(
    wish: Wish,
    mut hear: impl FnMut(&str) -> io::Result<()>,
) -> Result<(), String> {
    let text = |error: io::Error| error.to_string();
    let request = serde_json::to_string(&Request::Wallpaper(wish)).map_err(|e| e.to_string())?;
    let mut stream = UnixStream::connect(path())
        .map_err(|_| "zestshell is not running on this display".to_owned())?;
    stream
        .write_all(format!("{request}\n").as_bytes())
        .map_err(text)?;
    let mut kind = [0];
    stream.read_exact(&mut kind).map_err(text)?;
    if kind != *b"y" {
        let mut problem = String::new();
        stream.read_to_string(&mut problem).map_err(text)?;
        return Err(problem);
    }
    for line in BufReader::new(stream).lines() {
        hear(&(line.map_err(text)? + "\n")).map_err(text)?;
    }
    Ok(())
}

pub fn wish(words: &[String]) -> Result<Option<Wish>, String> {
    let mut wish = Wish::default();
    let mut only_checks = false;
    let mut words = words.iter();
    while let Some(word) = words.next() {
        let mut value = || {
            words
                .next()
                .cloned()
                .ok_or_else(|| format!("{word} needs a value"))
        };
        match word.as_str() {
            "--check" => only_checks = true,
            "--title" => wish.title = value()?,
            "--monitor" => wish.monitor = Some(value()?),
            "--endings" => {
                let endings = value()?.to_lowercase();
                wish.endings = endings.split(',').map(str::to_owned).collect();
            }
            "--used" => {
                let used = value()?;
                match used.split_once('=').filter(|_| !used.starts_with('/')) {
                    Some((monitor, file)) => {
                        wish.own.insert(monitor.to_owned(), file.into());
                    }
                    None => wish.every = Some(used.into()),
                }
            }
            _ => return Err(format!("{word} is not known")),
        }
    }
    Ok((!only_checks).then_some(wish))
}

pub fn confirmation(words: &[String]) -> Result<Confirmation, String> {
    let mut wanted = Confirmation::default();
    let mut words = words.iter();
    while let Some(word) = words.next() {
        let mut value = || {
            words
                .next()
                .cloned()
                .ok_or_else(|| format!("{word} needs a value"))
        };
        match word.as_str() {
            "--text" => wanted.text = value()?,
            "--yes" => wanted.yes = value()?,
            "--no" => wanted.no = value()?,
            "--everywhere" => wanted.everywhere = true,
            "--seconds" => {
                wanted.seconds = value()?
                    .parse()
                    .ok()
                    .filter(|seconds| (1..=3600).contains(seconds))
                    .ok_or("--seconds needs a number from 1 to 3600")?;
            }
            option if option.starts_with('-') => return Err(format!("{option} is not known")),
            question if wanted.question.is_empty() => wanted.question = question.to_owned(),
            _ => return Err("there is more than one question. Put it in quotes".into()),
        }
    }
    if wanted.question.is_empty() {
        return Err("confirm needs a question".into());
    }
    Ok(wanted)
}

pub fn question(words: &[String], input: &str) -> Result<(Question, bool), String> {
    let mut question = Question {
        prompt: "Choose".into(),
        ..Question::default()
    };
    let mut separator = '\n';
    let mut words = words.iter();
    while let Some(word) = words.next() {
        let mut value = || {
            words
                .next()
                .cloned()
                .ok_or_else(|| format!("{word} needs a value"))
        };
        match word.as_str() {
            "-p" => question.prompt = value()?,
            "-mesg" => question.message = value()?,
            "-format" => {
                question.by_number = match value()?.as_str() {
                    "i" => true,
                    "s" => false,
                    other => return Err(format!("the format {other} is not known")),
                };
            }
            "-selected-row" => {
                question.chosen = value()?
                    .parse()
                    .map_err(|_| "-selected-row needs a number".to_owned())?;
            }
            "-sep" => {
                separator = match value()?.as_str() {
                    "\\0" => '\0',
                    "\\n" => '\n',
                    other => other.chars().next().unwrap_or('\n'),
                };
            }
            "-no-custom" => question.only_choices = true,
            "-dmenu" | "-i" | "-markup-rows" | "-show-icons" => {}
            "-l" | "-theme" | "-theme-str" | "-width" | "-lines" => {
                value()?;
            }
            _ => return Err(format!("{word} is not known")),
        }
    }
    question.choices = input
        .split(separator)
        .map(str::to_owned)
        .filter(|line| !line.is_empty())
        .collect();
    Ok((question, separator == '\0'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_options_of_rofi_are_read() {
        let words = [
            "-dmenu",
            "-i",
            "-p",
            "Pick",
            "-format",
            "i",
            "-selected-row",
            "2",
        ]
        .map(str::to_owned);
        let (question, _) = question(&words, "a\nb\n\nc\n").unwrap();
        assert_eq!(question.prompt, "Pick");
        assert!(question.by_number);
        assert_eq!(question.chosen, 2);
        assert_eq!(question.choices, ["a", "b", "c"]);
        for wrong in [&["-p"][..], &["-format", "q"], &["-other"]] {
            let words: Vec<String> = wrong.iter().map(|word| (*word).to_owned()).collect();
            assert!(super::question(&words, "").is_err());
        }
    }

    #[test]
    fn a_question_with_two_answers_is_read() {
        let read = |words: &[&str]| {
            let words: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
            confirmation(&words)
        };
        let known = read(&["--yes", "Keep", "Keep this?", "--seconds", "20"]).unwrap();
        assert_eq!((known.question.as_str(), known.seconds), ("Keep this?", 20));
        assert_eq!((known.yes.as_str(), known.no.as_str()), ("Keep", "No"));
        assert!(!known.everywhere);
        assert!(read(&["--everywhere", "Keep this?"]).unwrap().everywhere);
        for wrong in [
            &[][..],
            &["--yes"],
            &["a", "b"],
            &["a", "--seconds", "0"],
            &["a", "--other"],
        ] {
            assert!(read(wrong).is_err(), "{wrong:?}");
        }
    }

    #[test]
    fn a_wish_for_a_picture_is_read() {
        let read = |words: &[&str]| {
            let words: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
            wish(&words)
        };
        let words = [
            "--monitor",
            "DP-1",
            "--used",
            "/a=b.png",
            "--used",
            "DP-1=/c=d.png",
            "--endings",
            "png,MP4",
            "--title",
            "Lock",
        ];
        let known = read(&words).unwrap().unwrap();
        assert_eq!(known.monitor.as_deref(), Some("DP-1"));
        assert_eq!(known.every, Some("/a=b.png".into()));
        assert_eq!(known.own["DP-1"], PathBuf::from("/c=d.png"));
        assert_eq!(known.endings, ["png", "mp4"]);
        assert_eq!(known.title, "Lock");
        assert_eq!(read(&["--check"]).unwrap(), None);
        assert_eq!(read(&[]).unwrap(), Some(Wish::default()));
        assert!(read(&["--used"]).is_err() && read(&["a.png"]).is_err());
    }

    #[test]
    fn a_request_crosses_the_socket() {
        let (mut from, to) = UnixStream::pair().unwrap();
        let request = Request::Words(vec!["workspace".into(), "2".into()]);
        let text = serde_json::to_string(&request).unwrap() + "\n";
        from.write_all(text.as_bytes()).unwrap();
        assert_eq!(receive(&to).unwrap(), request);
    }
}

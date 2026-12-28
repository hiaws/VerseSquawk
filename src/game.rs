//! What the game's own files say about its telemetry service. They are only read, and nothing but
//! these few values is taken from them.
use std::path::{Path, PathBuf};
use zeroize::Zeroizing;

pub const DEFAULT_PORT: u16 = 2942;

pub struct Settings {
    pub folder: PathBuf,
    pub passphrase: Zeroizing<String>,
    pub port: u16,
    pub enabled: bool,
}

/// The settings in this folder, such as ...\StarCitizen\LIVE. Without one, it is the folder of the
/// game that the RSI Launcher started last.
pub fn settings(folder: Option<&Path>) -> Result<Settings, String> {
    let folder = match folder {
        Some(folder) => folder.to_path_buf(),
        None => last_started().ok_or("The RSI Launcher's log does not say where the game is.")?,
    };
    let cfg = read(&folder.join("user.cfg")).unwrap_or_default();
    let xml = Zeroizing::new(newest_profile(&folder).unwrap_or_default());
    let either = |variable: &str, name: &str| cvar(&cfg, variable).or_else(|| setting(&xml, name));
    let passphrase = either("server.game.telemetry.passphrase", "GameTelemetryPassphrase").map(Zeroizing::new);
    let passphrase = passphrase.map(|p| Zeroizing::new(p.trim().to_string())).filter(|p| !p.is_empty());
    Ok(Settings {
        passphrase: passphrase.ok_or_else(|| format!("There is no telemetry passphrase in the settings of {}.", folder.display()))?,
        port: cvar(&cfg, "grpc.client.server.port").and_then(|p| p.parse().ok()).filter(|p| *p >= 1024).unwrap_or(DEFAULT_PORT),
        enabled: either("server.game.telemetry.enabled", "GameTelemetryEnabled").is_none_or(|on| on != "0"),
        folder,
    })
}

fn read(file: &Path) -> Option<String> {
    std::fs::read(file).ok().map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

fn last_started() -> Option<PathBuf> {
    let logs = PathBuf::from(std::env::var_os("APPDATA")?).join(r"rsilauncher\logs");
    // The launcher starts a new file when the log is full.
    ["log.log", "log.old.log"].iter().find_map(|name| last_launch(&read(&logs.join(name))?))
}

/// The folder in the last line such as `Launching Star Citizen LIVE from (D:\\...\\LIVE)`.
fn last_launch(log: &str) -> Option<PathBuf> {
    let line = log.lines().rev().find(|line| line.contains("Launching Star Citizen "))?;
    let folder = line.split_once(" from (")?.1.rsplit_once(')')?.0;
    (!folder.is_empty()).then(|| folder.replace(r"\\", r"\").into())
}

/// The profile that the game saved last. Usually there is only one.
fn newest_profile(folder: &Path) -> Option<String> {
    let clients = std::fs::read_dir(folder.join("user").join("client")).ok()?;
    let files = clients.flatten().map(|client| client.path().join("Profiles").join("default").join("attributes.xml"));
    read(&files.filter_map(|file| Some((file.metadata().ok()?.modified().ok()?, file))).max()?.1)
}

/// The value of a console variable in user.cfg, from a line such as `name = value`.
fn cvar(cfg: &str, wanted: &str) -> Option<String> {
    let lines = cfg.lines().filter_map(|line| line.split_once('='));
    let found = lines.filter(|(name, _)| name.trim().eq_ignore_ascii_case(wanted)).next_back()?;
    Some(found.1.replace('"', "").trim().to_string())
}

/// The value of a setting, from a line such as <Attr name="Volume" value="50"/>.
fn setting(xml: &str, wanted: &str) -> Option<String> {
    xml.split("<Attr").skip(1).find_map(|row| {
        let (mut name, mut value) = (None, None);
        let mut rest = row;
        while let Some((key, after)) = rest.split_once('=') {
            let after = after.trim_start();
            let quote = after.chars().next().filter(|quote| matches!(quote, '"' | '\''))?;
            let (text, next) = after[1..].split_once(quote)?;
            match key.trim() {
                "name" => name = Some(text),
                "value" => value = Some(text),
                _ => {}
            }
            rest = next;
            if rest.trim_start().starts_with(['/', '>']) {
                break;
            }
        }
        if name? != wanted {
            return None;
        }
        unescape(value?)
    })
}

/// Turns &amp; and the like back into what they stand for. None if one makes no sense.
fn unescape(text: &str) -> Option<String> {
    let mut parts = text.split('&');
    let mut plain = parts.next()?.to_string();
    for part in parts {
        let (name, after) = part.split_once(';')?;
        plain.push(match name {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            _ => {
                let number = name.strip_prefix('#')?;
                let code = match number.strip_prefix('x') {
                    Some(hex) => u32::from_str_radix(hex, 16),
                    None => number.parse(),
                };
                char::from_u32(code.ok()?)?
            }
        });
        plain.push_str(after);
    }
    Some(plain)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROFILE: &str = r#"<Attributes Version="35">
 <Attr name="GameTelemetryPassphraseOld" value="no"/>
 <Attr name="GameTelemetryEnabled" value="1"/>
 <Attr name="GameTelemetryPassphrase" value="made &amp;up&lt; "/>
</Attributes>"#;

    #[test]
    fn settings_are_found_and_user_cfg_wins() {
        let game = std::env::temp_dir().join(format!("transponder-game-{}", std::process::id()));
        let profile = game.join("user/client/0/Profiles/default");
        std::fs::create_dir_all(&profile).unwrap();
        assert!(settings(Some(&game)).is_err());
        std::fs::write(profile.join("attributes.xml"), PROFILE).unwrap();
        let s = settings(Some(&game)).unwrap();
        assert!(*s.passphrase == "made &up<" && s.port == 2942 && s.enabled);
        std::fs::write(game.join("user.cfg"), "; note\nGrpc.Client.Server.Port = 3000\r\nserver.game.telemetry.enabled=0\n").unwrap();
        let s = settings(Some(&game)).unwrap();
        assert!(s.port == 3000 && !s.enabled);
        std::fs::remove_dir_all(&game).unwrap();
    }

    #[test]
    fn broken_settings_are_not_guessed() {
        for bad in ["", r#"<Attr name="A" value="1&odd;"/>"#, r#"<Attr name="A" value="cut o"#, r#"<Attr name="B" value="A"/>"#] {
            assert_eq!(setting(bad, "A"), None, "{bad}");
        }
        assert_eq!(cvar("; a = 1", "a"), None);
    }

    #[test]
    fn the_last_start_in_the_launchers_log_counts() {
        let log = r#"{ "x": "[Launcher::launch] Launching Star Citizen PTU from (D:\\Games (old)\\PTU)"  },
{ "x": "[Launcher::launch] Launching Star Citizen LIVE from (D:\\Games (old)\\LIVE)"  },
{ "x": "[Launcher::launch] Deleting D:\\Games\\loginData.json for LIVE"  },"#;
        assert_eq!(last_launch(log), Some(r"D:\Games (old)\LIVE".into()));
        assert_eq!(last_launch("Launching Star Citizen LIVE from ("), None);
    }
}

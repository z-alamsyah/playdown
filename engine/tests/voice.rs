//! Speech to text on the real program. whisper.cpp and Homebrew are made up.
#![cfg(feature = "demo")]

mod common;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use common::{Desktop, Place};
use serde_json::{json, Value};
use std::fs::{self, File};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// Says how it was run, and how much it was given to hear.
const WHISPER: &str = r#"#!/bin/sh
echo "[BLANK_AUDIO]"
echo "$(basename "$2") $3 $5 $6 has $(wc -c <"$4" | tr -d ' ') bytes"
[ "$6" = xx ] && { echo "no such language" >&2; exit 1; }
exit 0
"#;
/// "Installs" by putting it beside itself.
const BREW: &str = r#"#!/bin/sh
[ "$*" = "install whisper.cpp" ] || exit 1
cp "$(dirname "$0")/whisper" "$(dirname "$0")/whisper-cli"
"#;

fn program(path: &Path, text: &str) {
    fs::write(path, text).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn recording() -> Value {
    let mut sound = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
    sound.extend(16_000u32.to_le_bytes());
    sound.extend([0, 0, 0, 0, 2, 0, 16, 0]);
    sound.extend(b"data\0\0\0\0");
    sound.resize(300_000, 1);
    json!(B64.encode(sound))
}

#[test]
fn what_is_said_becomes_text() {
    let place = Place::new("voice");
    let person = place.person();
    let programs = person.join("programs");
    fs::create_dir(&programs).unwrap();
    let path = "export PATH=\"$HOME/programs:$PATH\"\n";
    fs::write(person.join(".profile"), path).unwrap();
    program(&programs.join("whisper"), WHISPER);
    program(&programs.join("brew"), BREW);
    let started = place.command("start").env("SHELL", "/bin/sh").output();
    assert!(started.unwrap().status.success());
    let mut desktop = Desktop::connect(&place);
    desktop.wait(20);

    let state = desktop.ask("voice_status", json!({}));
    let models = person.join(".playdown/models");
    assert_eq!(state["models"], json!([]));
    assert_eq!(state["models_dir"], json!(models));
    assert_eq!(
        (&state["installing"], &state["downloading"]),
        (&json!(false), &json!(false))
    );
    assert_eq!(state["brew"], true);
    let cli = programs.join("whisper-cli");
    if state["cli"].is_null() {
        let no = desktop.refused(
            "voice_transcribe",
            json!({ "dataBase64": recording(), "model": "a.bin" }),
        );
        assert_eq!(no, "whisper-cli is not installed");
        let installed = desktop.ask("voice_install_cli", json!({}));
        assert_eq!(installed, json!(cli));
    } else {
        // The one of whoever runs the tests. It is not touched.
        program(&cli, WHISPER);
    }
    assert_eq!(desktop.ask("voice_status", json!({}))["cli"], json!(cli));

    let mut say = json!({ "dataBase64": recording(), "model": "a.bin" });
    assert_eq!(
        desktop.refused("voice_transcribe", say.clone()),
        "no such model"
    );
    fs::create_dir_all(&models).unwrap();
    File::create(models.join("a.bin"))
        .unwrap()
        .set_len(20 << 20)
        .unwrap();
    assert_eq!(
        desktop.ask("voice_status", json!({}))["models"],
        json!(["a.bin"])
    );
    let text = desktop.ask("voice_transcribe", say.clone());
    assert_eq!(text, "a.bin -f -l auto has 300000 bytes");
    say["lang"] = json!("xx");
    assert_eq!(
        desktop.refused("voice_transcribe", say.clone()),
        "no such language"
    );
    say["dataBase64"] = json!("aGVsbG8=");
    let no = desktop.refused("voice_transcribe", say.clone());
    assert_eq!(no, "not a recording of 16 kHz, mono, 16 bits");
    say["lang"] = json!("id; rm");
    assert_eq!(desktop.refused("voice_transcribe", say), "bad arguments");
    // Nothing of it is left.
    let left = fs::read_dir(&place.0).unwrap().flatten();
    let left: Vec<_> = left
        .filter(|file| file.file_name().to_string_lossy().contains("sound"))
        .collect();
    assert!(left.is_empty(), "{left:?}");

    let own = desktop.refused("voice_remove", json!({ "what": "cli" }));
    assert!(
        own.starts_with("it was not installed with Homebrew"),
        "{own}"
    );
    let model = json!({ "what": "model", "model": "a.bin" });
    desktop.ask("voice_remove", model.clone());
    assert_eq!(desktop.refused("voice_remove", model), "no such model");
    assert!(!models.join("a.bin").exists());
    assert_eq!(
        desktop.refused("voice_setup_stop", json!({})),
        "bad arguments"
    );
    let progress = desktop.ask("voice_download_progress", json!({}));
    assert_eq!(progress, json!({ "done": 0, "total": 574_041_195 }));
}

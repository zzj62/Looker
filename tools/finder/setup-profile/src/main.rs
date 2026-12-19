use serde_json::{Value, json};
use std::{env, fs, io, path::Path};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn read(p: &Path) -> Result<Value> {
    if !p.try_exists()? {
        return Ok(json!({}));
    }
    let v: Value = serde_json::from_slice(&fs::read(p)?)?;
    if !v.is_object() {
        return Err("Expected JSON object".into());
    }
    Ok(v)
}

fn save(p: &Path, v: &Value) -> Result<()> {
    let tmp = p.with_extension("finder.tmp");
    let mut file = fs::File::create_new(&tmp)?;
    let result = (|| -> io::Result<()> {
        serde_json::to_writer_pretty(&mut file, v)?;
        file.sync_all()?;
        drop(file);
        if p.try_exists()? {
            let backup = p.with_extension("before-finder.json");
            if !backup.try_exists()? {
                fs::copy(p, backup)?;
            }
        }
        fs::rename(&tmp, p)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    Ok(result?)
}

fn migrate(app: &Path, profile: &Path, locale: &str) -> Result<()> {
    let data = app.join("data");
    let markers = [app.join("portable"), app.join("portable.txt")];
    let legacy = data.is_dir() || markers.iter().any(|m| m.is_file());
    fs::create_dir_all(profile)?;
    let dest = profile.join("settings.json");
    let mut settings = read(&dest)?;
    let installed = profile.join("finder-installed");
    if legacy || !installed.exists() || !dest.exists() {
        let defaults: Value = serde_json::from_str(include_str!("../../profile.json"))?;
        let map = settings.as_object_mut().unwrap();
        map.extend(defaults.as_object().unwrap().clone());
        if legacy {
            let src = read(&data.join("settings.json"))?;
            for (key, value) in src.as_object().unwrap() {
                if !value.is_null()
                    && (!map.contains_key(key)
                        || !matches!(value,Value::Array(a) if a.is_empty())
                            && !matches!(value,Value::Object(o) if o.is_empty()))
                {
                    map.insert(key.clone(), value.clone());
                }
            }
            let views = data.join("folder_views.json");
            if views.try_exists()? {
                let target = profile.join("folder_views.json");
                let old = read(&target)?;
                let mut merged = read(&views)?;
                let rows = merged["folders"].as_array_mut().ok_or("Missing views")?;
                if let Some(other) = old["folders"].as_array() {
                    for row in other {
                        if !rows.iter().any(|r| r["path"] == row["path"]) {
                            rows.push(row.clone());
                        }
                    }
                }
                save(&target, &merged)?;
            }
        }
        for k in [
            "keep_running",
            "open_folders_in_arke",
            "win_e_opens_arke",
            "tray_icon",
            "autostart",
        ] {
            settings[k] = json!(true);
        }
        settings["update_auto"] = json!(true);
        let language = match locale {
            "es" | "ru" | "ja" => locale,
            "zh" => "zh_cn",
            _ => "en",
        };
        settings
            .as_object_mut()
            .unwrap()
            .entry("language")
            .or_insert(json!(language));
        save(&dest, &settings)?;
        fs::write(installed, b"1")?;
    }
    // Pre-0.14.2 setup always disabled updates. Migrate once, then honor opt-out.
    let marker = profile.join("looker-signed-updates");
    if !marker.exists() {
        if settings["update_auto"] != true {
            settings["update_auto"] = json!(true);
            save(&dest, &settings)?;
        }
        fs::write(marker, b"1")?;
    }
    // detect_portable also treats a data directory alone as a portable installation.
    if data.is_dir() {
        let backup = (0u32..)
            .map(|i| app.join(format!("legacy-data-{i}")))
            .find(|path| !path.exists())
            .unwrap();
        fs::rename(data, backup)?;
    }
    for m in markers {
        if m.is_file() {
            fs::remove_file(m)?;
        }
    }
    Ok(())
}
fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().collect();
    migrate(
        Path::new(&args[1]),
        Path::new(&args[2]),
        args.get(3).and_then(|s| s.to_str()).unwrap_or("en"),
    )
}

#[test]
fn upgrade_data_only_then_preserve_user_choice() -> Result<()> {
    let root = env::temp_dir().join(format!("finder-migration-{}", std::process::id()));
    fs::create_dir(&root)?;
    let app = root.join("app");
    let profile = root.join("profile");
    fs::create_dir_all(app.join("data"))?;
    fs::write(app.join("data/settings.json"), br#"{"ui_scale":125}"#)?;
    fs::write(
        app.join("data/folder_views.json"),
        br#"{"version":1,"folders":[{"path":"A","view":"gallery"}]}"#,
    )?;
    migrate(&app, &profile, "es")?;
    assert!(!app.join("data").exists());
    assert!(app.join("legacy-data-0/settings.json").is_file());
    let path = profile.join("settings.json");
    let mut s = read(&path)?;
    assert_eq!(s["ui_scale"], 125);
    assert_eq!(s["language"], "es");
    for k in [
        "keep_running",
        "autostart",
        "open_folders_in_arke",
        "win_e_opens_arke",
    ] {
        assert_eq!(s[k], true);
    }
    assert_eq!(
        read(&profile.join("folder_views.json"))?["folders"][0]["view"],
        "gallery"
    );
    assert_eq!(s["update_auto"], true);
    s["update_auto"] = json!(false);
    s["win_e_opens_arke"] = json!(false);
    save(&path, &s)?;
    migrate(&app, &profile, "es")?;
    assert_eq!(read(&path)?["update_auto"], false);
    assert_eq!(read(&path)?["win_e_opens_arke"], false);
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn setup_languages_and_updates() -> Result<()> {
    let dir = env::temp_dir().join(format!("looker-languages-{}", std::process::id()));
    fs::create_dir(&dir)?;
    for (locale, expected) in [
        ("en", "en"),
        ("es", "es"),
        ("ru", "ru"),
        ("zh", "zh_cn"),
        ("ja", "ja"),
        ("unknown", "en"),
    ] {
        let profile = dir.join(locale);
        migrate(&dir, &profile, locale)?;
        migrate(&dir, &profile, "ru")?;
        assert_eq!(read(&profile.join("settings.json"))?["language"], expected);
    }
    fs::remove_dir_all(dir)?;
    Ok(())
}

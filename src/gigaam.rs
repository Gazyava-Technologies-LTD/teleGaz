//! Необязательный адаптер GigaAM. Rust запускает Python только после выбора
//! этой модели. Python и PyTorch не входят в базовый дистрибутив teleGaz.
use crate::i18n::{tr, tr_format};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::{
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    time::Duration,
};

pub const GIGA: &[(&str, &str, u64)] = &[
    ("v4_rnnt", "GigaAM v4 RNNT", 486398230),
    ("v3_e2e_rnnt", "GigaAM v3 E2E", 449184588),
];
pub fn name(id: &str) -> Option<&'static str> {
    GIGA.iter().find(|row| row.0 == id).map(|row| row.1)
}
fn python(dir: &Path) -> PathBuf {
    dir.join(if cfg!(windows) {
        "gigaam-env/Scripts/python.exe"
    } else {
        "gigaam-env/bin/python"
    })
}
pub fn ready(dir: &Path, id: &str) -> bool {
    let root = dir.join(id);
    let valid = |f: &str, size: u64| {
        root.join(f)
            .metadata()
            .is_ok_and(|m| m.is_file() && m.len() == size)
    };
    python(dir).is_file()
        && root.join("ready").is_file()
        && match id {
            "v3_e2e_rnnt" => {
                valid("v3_e2e_rnnt.ckpt", 448929252) && valid("v3_e2e_rnnt_tokenizer.model", 255336)
            }
            "v4_rnnt" => {
                valid("v4_rnnt.ckpt", 486368170)
                    && valid("v4_rnnt_raw_tokenizer.model", 15374)
                    && valid("v4_rnnt_e2e_tokenizer.model", 14686)
            }
            _ => false,
        }
}
fn process(program: &Path) -> Command {
    let mut c = Command::new(program);
    #[cfg(windows)]
    c.creation_flags(0x08000000);
    c
}
fn script(dir: &Path, id: &str, op: &str, threads: usize) -> Command {
    let mut c = process(&python(dir));
    c.args(["-I", "-X", "utf8", "-c", include_str!("gigaam.py"), op])
        .arg(dir.join(id))
        .arg(id)
        .arg(threads.to_string())
        .current_dir(dir);
    c
}

/// Читаем stdout параллельно с записью PCM и чтением stderr. Иначе при
/// заполнении одного из каналов родитель и дочерний процесс ждут друг друга.
fn execute(
    mut cmd: Command,
    pcm: &[f32],
    mut step: impl FnMut(&str) -> bool,
) -> Result<(), String> {
    let mut proc = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            tr_format!(
                "Не удалось запустить uv или Python / {e}",
                "Could not launch uv or Python / {e}"
            )
        })?;
    let (mut input, output, mut errors) = (
        proc.stdin.take().unwrap(),
        proc.stdout.take().unwrap(),
        proc.stderr.take().unwrap(),
    );
    std::thread::scope(|scope| {
        let (tx, rx) = mpsc::channel();
        scope.spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let err = scope.spawn(move || {
            let mut b = Vec::new();
            let _ = errors.read_to_end(&mut b);
            String::from_utf8_lossy(&b).to_string()
        });
        let writer = scope.spawn(move || -> std::io::Result<()> {
            for chunk in pcm.chunks(16000) {
                let bytes: Vec<_> = chunk.iter().flat_map(|x| x.to_le_bytes()).collect();
                input.write_all(&bytes)?;
            }
            drop(input);
            Ok(())
        });
        let mut stop = false;
        loop {
            let line = match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(l) => l,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => String::new(),
            };
            if !step(&line) {
                let _ = proc.kill();
                stop = true;
                break;
            }
        }
        let status = proc.wait().map_err(|e| e.to_string())?;
        if stop {
            return Err(tr("Отменено", "Cancelled").into());
        }
        let err = err.join().unwrap_or_default();
        if !status.success() {
            return Err(format!(
                "GigaAM / {}",
                err.lines()
                    .rev()
                    .find(|s| !s.trim().is_empty())
                    .unwrap_or(tr("ошибка запуска", "launch failed"))
            ));
        }
        writer
            .join()
            .map_err(|_| tr("Ошибка передачи звука", "Could not transfer audio").to_owned())?
            .map_err(|e| e.to_string())
    })
}

pub fn install(
    dir: &Path,
    id: &str,
    mut progress: impl FnMut(u64, u64) -> bool,
) -> Result<(), String> {
    name(id).ok_or(tr(
        "Модель не входит в каталог",
        "This model is not in the catalog",
    ))?;
    let uv = Path::new(if cfg!(windows) { "uv.exe" } else { "uv" });
    let env = dir.join("gigaam-env");
    if !python(dir).is_file() {
        let mut cmd = process(uv);
        cmd.args(["venv", "--python", "3.12"]).arg(&env);
        execute(cmd, &[], |_| progress(0, 0))?;
    }
    // Фиксируем ревизию, API и версии CPU-колёс. Системный Python не меняется.
    if !env.join("installed-v1").is_file() {
        let mut cmd = process(uv);
        cmd.args(["pip", "install", "--python"]).arg(python(dir));
        if !cfg!(target_os = "macos") {
            cmd.args(["--torch-backend", "cpu"]);
        }
        cmd.args(["torch==2.8.0","torchaudio==2.8.0",
        "https://github.com/salute-developers/GigaAM/archive/323ca6982c2238f9a7dd728e769dce09e1bcb908.zip"]);
        execute(cmd, &[], |_| progress(0, 0))?;
        std::fs::write(env.join("installed-v1"), "1").map_err(|e| e.to_string())?;
    }
    let (mut done, mut total) = (0, 0);
    execute(script(dir, id, "install", 4), &[], |line| {
        if let Some((a, b)) = line.split_once(' ')
            && let (Ok(x), Ok(y)) = (a.parse(), b.parse())
        {
            done = x;
            total = y
        }
        progress(done, total)
    })
}
pub fn run(
    dir: &Path,
    id: &str,
    pcm: &[f32],
    threads: usize,
    mut keep: impl FnMut(f32) -> bool,
) -> Result<Vec<(f32, f32, String)>, String> {
    if !ready(dir, id) {
        return Err(tr(
            "Установите GigaAM во вкладке «Модели»",
            "Install GigaAM from the Models tab",
        )
        .into());
    }
    let mut chunks = vec![];
    let mut pos = 0.;
    execute(script(dir, id, "run", threads), pcm, |line| {
        if let Some(result) = line.strip_prefix("TG ")
            && let Ok(row) = serde_json::from_str::<(f32, f32, String)>(result)
        {
            pos = row.1 * 16000. / pcm.len().max(1) as f32;
            chunks.push(row);
        }
        keep(pos)
    })?;
    if chunks.is_empty() {
        return Err(tr(
            "GigaAM не вернул ни одного фрагмента",
            "GigaAM returned no segments",
        )
        .into());
    }
    Ok(chunks)
}

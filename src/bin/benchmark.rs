//! Запускаем две модели в отдельных процессах, чтобы память одного прогона
//! не влияла на другой. Без GPUI, сети и фоновой записи с микрофона.
//! benchmark.exe [корневая_папка] [папка_результата]
#[path = "../engine.rs"]
mod engine;
#[path = "../i18n.rs"]
#[allow(dead_code)]
mod i18n;
#[path = "../metrics.rs"]
mod metrics;

use engine::{Precision, Recognizer};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufWriter, Write},
    path::Path,
    process::Command,
    time::Instant,
};

type Res<T> = Result<T, Box<dyn std::error::Error>>;

/// Windows сообщает пик резидентной памяти за всю жизнь данного процесса.
/// Счётчик включает и модель, и работающий с ней код, и буферы.
#[cfg(windows)]
fn peak_mib() -> f64 {
    #[repr(C)]
    struct Memory {
        size: u32,
        faults: u32,
        peak: usize,
        rest: [usize; 7],
    }
    #[link(name = "psapi")]
    unsafe extern "system" {
        fn GetProcessMemoryInfo(process: isize, pmc: *mut Memory, size: u32) -> i32;
    }
    let size = std::mem::size_of::<Memory>() as u32;
    let mut m = Memory {
        size,
        faults: 0,
        peak: 0,
        rest: [0; 7],
    };
    // SAFETY: -1 — псевдодескриптор текущего процесса. Буфер соответствует
    // PROCESS_MEMORY_COUNTERS и доступен на всём протяжении вызова.
    let ok = unsafe { GetProcessMemoryInfo(-1, &mut m, size) };
    if ok == 0 {
        return 0.0;
    }
    m.peak as f64 / 1048576.
}
#[cfg(not(windows))]
fn peak_mib() -> f64 {
    0.0
}

/// Сумма 12 равномерных отсчётов приближает нормальное распределение.
/// Мощность шума считаем по полной записи, включая паузы, до ограничения пиков.
fn add_noise(pcm: &mut [f32], mut seed: u64) {
    let rms =
        |x: &[f32]| (x.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>() / x.len() as f64).sqrt();
    let noise: Vec<f32> = pcm
        .iter()
        .map(|_| {
            let mut v = -6.;
            for _ in 0..12 {
                seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                v += ((seed >> 40) as f32) / 16777216.;
            }
            v
        })
        .collect();
    let multiplier = (rms(pcm) / rms(&noise) / 10f64.sqrt()) as f32;
    for (sample, n) in pcm.iter_mut().zip(noise) {
        *sample = (*sample + n * multiplier).clamp(-1., 1.);
    }
}
fn wav(path: &Path) -> Res<Vec<f32>> {
    let mut f = hound::WavReader::open(path)?;
    let spec = f.spec();
    if (spec.channels, spec.sample_rate, spec.bits_per_sample) != (1, 16000, 16) {
        return Err("Ожидается моно WAV 16 кГц, PCM16".into());
    }
    Ok(f.samples::<i16>()
        .map(|v| v.map(|s| f32::from(s) / 32768.))
        .collect::<Result<_, _>>()?)
}
fn manifest(path: &Path) -> Res<Vec<Value>> {
    Ok(fs::read_to_string(path)?
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?)
}

fn pass(root: &Path, out: &Path, p: Precision, profile: bool) -> Res<()> {
    let start = Instant::now();
    let asr = Recognizer::open(&root.join("models"), p, 4)?;
    let load = start.elapsed().as_secs_f64();
    let data = root.join("bench");
    let warmup = wav(&data.join("fleurs/0001.wav"))?;
    let first = asr.run(&warmup, "ru", 4, |_| true)?;
    let mut times = vec![];
    // Повторные замеры используют одну и ту же фразу с прогретой моделью.
    if profile {
        for _ in 0..5 {
            let r = asr.run(&warmup, "ru", 4, |_| true)?;
            if r.text != first.text {
                return Err("Повторный прогон дал другой текст".into());
            }
            times.push(r.seconds);
        }
        let mut log = fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(out.join("profile.jsonl"))?;
        writeln!(
            log,
            "{}",
            json!({"model":p.label(),"load":load,"first":first.seconds,"times":times,"peak_mib":peak_mib()})
        )?;
        return Ok(());
    }
    let mut log = BufWriter::new(fs::File::create(out.join(format!("{}.jsonl", p.label())))?);
    let mut total = 0;
    for group in ["fleurs", "opus", "noise", "synth"] {
        let dir = if group == "synth" { "synth" } else { "fleurs" };
        let rows = manifest(&data.join(dir).join("manifest.jsonl"))?;
        for (i, row) in rows.iter().enumerate() {
            let file = row["file"].as_str().ok_or("Нет поля file")?;
            let reference = row["text"].as_str().ok_or("Нет эталона")?;
            let mut pcm = wav(&data
                .join(if group == "opus" { "opus" } else { dir })
                .join(file))?;
            if group == "noise" {
                add_noise(&mut pcm, 20261229 + i as u64);
            }
            let r = asr.run(&pcm, "ru", 4, |_| true)?;
            let seconds = pcm.len() as f64 / 16000.;
            let entry = json!({"group":group,"file":file,"ref":reference,"gender":row["gender"],"duration":seconds,
                "time":r.seconds,"text":r.text,"score":metrics::score(reference,&r.text)});
            writeln!(log, "{entry}")?;
            total += 1;
            if total % 20 == 0 || i == rows.len() - 1 {
                log.flush()?;
                println!(
                    "{} · {group} {}/{} · {:.1} с",
                    p.label(),
                    i + 1,
                    rows.len(),
                    start.elapsed().as_secs_f32()
                );
            }
        }
    }
    let silence = asr.run(&vec![0.; 16000 * 30], "ru", 4, |_| true)?;
    fs::write(
        out.join(format!("{}-memory.json", p.label())),
        json!({"peak_mib":peak_mib(),"first":first.seconds,"load":load,"silence":silence.text})
            .to_string(),
    )?;
    Ok(())
}
/// Агрегируем пары по идентификатору и условию. Обнаруживаем недостающие записи,
/// вместо того чтобы незаметно посчитать показатель по разным наборам.
fn aggregate(out: &Path) -> Res<()> {
    let a = manifest(&out.join("INT4.jsonl"))?;
    let b = manifest(&out.join("FP32.jsonl"))?;
    if a.len() != b.len() || a.len() != 372 {
        return Err("Неполная выборка".into());
    }
    for (x, y) in a.iter().zip(&b) {
        for key in ["file", "group", "ref", "duration"] {
            assert_eq!(x[key], y[key]);
        }
    }
    let mut summary = json!({});
    for group in ["fleurs", "opus", "noise", "synth", "MALE", "FEMALE"] {
        let pairs = a
            .iter()
            .zip(&b)
            .filter(|(x, _)| {
                x["group"] == group || (x["group"] == "fleurs" && x["gender"] == group)
            })
            .collect::<Vec<_>>();
        let triples = pairs
            .iter()
            .map(|(x, y)| {
                (
                    x["ref"].as_str().unwrap().to_string(),
                    x["text"].as_str().unwrap().to_string(),
                    y["text"].as_str().unwrap().to_string(),
                )
            })
            .collect::<Vec<_>>();
        let mut result = metrics::compare(&triples);
        let duration = pairs
            .iter()
            .map(|(x, _)| x["duration"].as_f64().unwrap())
            .sum::<f64>();
        result["duration"] = json!(duration);
        for id in ["int4", "fp32"] {
            let mut t = pairs
                .iter()
                .map(|(x, y)| if id == "int4" { x } else { y }["time"].as_f64().unwrap())
                .collect::<Vec<_>>();
            t.sort_by(f64::total_cmp);
            let seconds = t.iter().sum::<f64>();
            let midpoint = (t[t.len() / 2] + t[(t.len() - 1) / 2]) * 0.5;
            result[id]["time"] = json!(seconds);
            result[id]["speed"] = json!(duration / seconds);
            result[id]["p50"] = json!(midpoint);
            result[id]["p95"] = json!(t[(t.len() * 95).div_ceil(100) - 1]);
        }
        summary[group] = result;
    }
    for model in ["INT4", "FP32"] {
        summary[model] = serde_json::from_str(&fs::read_to_string(
            out.join(format!("{model}-memory.json")),
        )?)?;
    }
    summary["profile"] = json!(manifest(&out.join("profile.jsonl"))?);
    fs::write(
        out.join("summary.json"),
        serde_json::to_string_pretty(&summary)?,
    )?;
    println!("{}", summary["fleurs"]);
    Ok(())
}
fn main() -> Res<()> {
    let exe = std::env::current_exe()?;
    let args: Vec<_> = std::env::args_os().collect();
    let root = args.get(1).map(Path::new).unwrap_or(exe.parent().unwrap());
    let dir = root.join(format!(
        "run-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs()
    ));
    let out = args.get(2).map(Path::new).unwrap_or(&dir);
    if args.len() > 3 {
        if args[3] == "summary" {
            return aggregate(out);
        }
        return pass(
            root,
            out,
            if args[3] == "INT4" {
                Precision::Int4
            } else {
                Precision::Fp32
            },
            args.len() > 4,
        );
    }
    fs::create_dir(out)?;
    // Время меряем последовательно. Чередование сглаживает эффект разогрева CPU.
    for model in ["INT4", "FP32", "FP32", "INT4", "INT4", "FP32"] {
        if !Command::new(&exe)
            .arg(root)
            .arg(out)
            .arg(model)
            .arg("profile")
            .status()?
            .success()
        {
            return Err("Ошибка прогона замеров".into());
        }
    }
    for model in ["INT4", "FP32"] {
        if !Command::new(&exe)
            .arg(root)
            .arg(out)
            .arg(model)
            .status()?
            .success()
        {
            return Err("Ошибка распознавания".into());
        }
    }
    aggregate(out)
}

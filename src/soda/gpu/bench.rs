//! Запуск из корня проекта в PowerShell
//!
//! ```text
//! $env:TELEGAZ_GPU_BENCH = "$env:TEMP/teleGaz-bench"
//! cargo test --release --bin teleGaz soda::gpu::bench -- --ignored --nocapture --test-threads=1
//! ```
//!
//! TELEGAZ_GPU_FRAMES меняет число кадров на серию (по умолчанию 100).
//! TELEGAZ_GPU_CASE ограничивает прогон одним сценарием из CASES.
//! TELEGAZ_GPU_SSAA=4 включает полное сглаживание, как клавиша F6 в игре.
//! Результаты замеряют путь от снимка симуляции до готового BGRA в памяти
//! процесса, включая чтение с GPU. Окно GPUI, VSync и показ на экране сюда
//! не входят. Экранный счётчик F3 замеряет доставку новых кадров отдельно.
use super::Gpu;
use crate::soda::{
    guest,
    render::{self, H, W},
    sim::{Dose, Glass},
};
use std::{env, fs, io::Write, path::PathBuf, time::Instant};

const CASES: [&str; 6] = ["mix", "rotate", "f5", "f5-orbit", "f5-gulp", "serve"];

/// Оба движка получают одни и те же снимки. Время подготовки рецепта
/// и траектории курсора не влияет на измерение отрисовки.
fn sequence(case: &str, count: usize) -> Vec<Glass> {
    let mut glass = Glass::default();
    for id in [16, 16, 28, 42, 84, 87] {
        glass.add(Dose::new(id, false)).unwrap();
    }
    for _ in 0..44 {
        glass.animate(0.1);
    }
    assert!(glass.ready() && !glass.bodies.is_empty());
    let seconds = match case {
        "mix" | "rotate" => {
            glass.stir();
            1.0
        }
        "f5" | "f5-orbit" => {
            glass.serve_manual().unwrap();
            glass.aim_at(0.12, 0., true);
            // Дождаться полной струи до старта измерений.
            glass.animate(0.1);
            glass.animate(0.1);
            1.0
        }
        "f5-gulp" => {
            glass.serve_manual().unwrap();
            glass.finish_manual();
            // Последний глоток меняет позу, выражение лица и силуэт.
            for _ in 0..300 {
                if glass.serving <= 0.222 {
                    break;
                }
                glass.animate(1. / 120.);
            }
            assert!(glass.manual && glass.volume == 0.);
            0.55
        }
        "serve" => {
            glass.serve().unwrap();
            0.85
        }
        _ => unreachable!(),
    };
    let step = 1. / count as f32;
    (1..=count)
        .map(|i| {
            let t = i as f32 * step;
            match case {
                "rotate" => glass.rotate(125. * step, 30. * step),
                "f5" | "f5-orbit" => {
                    if case == "f5-orbit" {
                        glass.rotate(105. * step, 0.);
                    }
                    glass.aim_at(
                        -0.14 + 0.52 * t,
                        0.09 * (std::f32::consts::TAU * t).sin(),
                        true,
                    );
                    assert!(glass.hits_mouth() && glass.pouring && glass.jet == 1.);
                }
                _ => {}
            }
            glass.animate(seconds * step);
            glass.clone()
        })
        .collect()
}

fn cpu_frame(g: &Glass, width: usize) -> Vec<u8> {
    if g.serving > 0. {
        guest::frame_wide(g, width)
    } else {
        render::frame_wide(g, width)
    }
}

/// Проверяем рабочую область по центру. В широком режиме один только
/// меняющийся фон ресторана мог бы замаскировать пропавший стакан.
fn center(frame: &[u8], width: usize) -> impl Iterator<Item = &[u8]> {
    let side = (width - 320) / 2 * 4;
    frame
        .chunks_exact(width * 4)
        .flat_map(move |row| row[side..side + 320 * 4].chunks_exact(4))
}

fn check(frame: &[u8], width: usize) {
    assert_eq!(frame.len(), width * H * 4);
    assert!(frame.chunks_exact(4).all(|p| p[3] == 255), "alpha");
    let mut low = u8::MAX;
    let mut high = 0;
    for pixel in center(frame, width) {
        let value = ((pixel[0] as u16 + pixel[1] as u16 * 2 + pixel[2] as u16) / 4) as u8;
        low = low.min(value);
        high = high.max(value);
    }
    assert!(high - low > 30, "empty image");
}

/// Эффекты освещения и отражений могут различаться. Записываем среднее
/// отклонение каналов для сравнения, без требования пиксельного совпадения.
fn mean_error(cpu: &[u8], gpu: &[u8], width: usize) -> f64 {
    let sum: usize = center(cpu, width)
        .zip(center(gpu, width))
        .flat_map(|(a, b)| (0..3).map(move |k| a[k].abs_diff(b[k]) as usize))
        .sum();
    sum as f64 / (320 * H * 3) as f64
}

struct Run {
    frame: Vec<u8>,
    ms: Vec<f64>,
    changed: usize,
}

fn measure(states: &[Glass], width: usize, mut draw: impl FnMut(&Glass, usize) -> Vec<u8>) -> Run {
    // Загрузка шейдеров, генерация исходной сетки и первое заполнение
    // кэша не должны искажать стабильную частоту кадров.
    for _ in 0..8 {
        std::hint::black_box(draw(&states[0], width));
    }
    let mut ms = Vec::with_capacity(states.len());
    let mut frame = Vec::new();
    let mut first = Vec::new();
    let mut last = Vec::new();
    for (i, state) in states.iter().enumerate() {
        let start = Instant::now();
        let bytes = draw(state, width);
        ms.push(start.elapsed().as_secs_f64() * 1000.);
        // Перемещаем буфер, без копирования и записи на диск внутри цикла.
        if i == 0 {
            first = bytes;
        } else if i == states.len() / 2 {
            frame = bytes;
        } else if i + 1 == states.len() {
            last = bytes;
        }
    }
    for sample in [&first, &frame, &last] {
        check(sample, width);
    }
    let changed = center(&first, width)
        .zip(center(&last, width))
        .filter(|(a, b)| (0..3).any(|k| a[k].abs_diff(b[k]) > 4))
        .count();
    assert!(changed > 100, "frozen scene, {changed} pixels changed");
    Run { frame, ms, changed }
}

#[test]
#[ignore = "Explicit local benchmark using a real GPU"]
fn compare_renderers() {
    let Some(path) = env::var_os("TELEGAZ_GPU_BENCH").filter(|p| !p.is_empty()) else {
        return;
    };
    let dir = PathBuf::from(path);
    fs::create_dir_all(&dir).unwrap();
    let count = env::var("TELEGAZ_GPU_FRAMES")
        .map(|s| s.parse::<usize>().expect("TELEGAZ_GPU_FRAMES"))
        .unwrap_or(100);
    assert!((16..=10_000).contains(&count));
    let only = env::var("TELEGAZ_GPU_CASE").ok();
    if let Some(case) = &only {
        assert!(CASES.contains(&case.as_str()), "choose from {CASES:?}");
    }
    let start = Instant::now();
    let mut gpu = Gpu::new().expect("GPU initialization failed");
    gpu.supersample = env::var("TELEGAZ_GPU_SSAA").is_ok_and(|s| s == "4");
    let samples = if gpu.supersample { 4 } else { 1 };
    let hardware = format!(
        "{}\nsamples {samples}\ninit_ms {:.2}\n",
        gpu.name,
        start.elapsed().as_secs_f64() * 1000.
    );
    print!("{hardware}");
    fs::write(dir.join("adapter.txt"), hardware).unwrap();
    let mut summary = fs::File::create(dir.join("results.tsv")).unwrap();
    let mut samples = fs::File::create(dir.join("samples.tsv")).unwrap();
    let header = "scene\twidth\theight\tengine\tframes\tfps\tmean_ms\tp50_ms\tp95_ms\twithin_240_pct\tchanged_px\tcpu_gpu_mae";
    println!("{header}");
    writeln!(summary, "{header}").unwrap();
    writeln!(samples, "scene\twidth\tengine\tframe\tms").unwrap();
    for width in [W, 1108] {
        for case in CASES {
            if only.as_deref().is_some_and(|s| s != case) {
                continue;
            }
            let states = sequence(case, count);
            let cpu = measure(&states, width, cpu_frame);
            let hw = measure(&states, width, |g, w| gpu.render(g, w).unwrap());
            let error = mean_error(&cpu.frame, &hw.frame, width);
            for (engine, run) in [("cpu", cpu), ("gpu", hw)] {
                let name = format!("{case}-{width}-{engine}.bgra");
                fs::write(dir.join(name), run.frame).unwrap();
                let mut ms = run.ms;
                for (i, elapsed) in ms.iter().enumerate() {
                    writeln!(samples, "{case}\t{width}\t{engine}\t{i}\t{elapsed:.6}").unwrap();
                }
                ms.sort_unstable_by(f64::total_cmp);
                let mean = ms.iter().sum::<f64>() / count as f64;
                let fps = 1000. / mean;
                let p50 = ms[(count * 50).div_ceil(100) - 1];
                let p95 = ms[(count * 95).div_ceil(100) - 1];
                let budget =
                    100. * ms.iter().filter(|&&m| m <= 1000. / 240.).count() as f64 / count as f64;
                let changed = run.changed;
                let line = format!(
                    "{case}\t{width}\t{H}\t{engine}\t{count}\t{fps:.1}\t{mean:.3}\t{p50:.3}\t{p95:.3}\t{budget:.1}\t{changed}\t{error:.2}"
                );
                println!("{line}");
                writeln!(summary, "{line}").unwrap();
            }
        }
    }
}

/// Проверка на настоящем адаптере. Разные размеры раскладки строк,
// смена камеры, отключение SSAA и появление лужи должны сбрасывать
/// только нужные части кэша. В CI без адаптера тест не запрашивает GPU.
#[test]
#[ignore = "Explicit local GPU regression test"]
fn accelerated_scene_changes() {
    let Some(path) = env::var_os("TELEGAZ_GPU_BENCH").filter(|p| !p.is_empty()) else {
        return;
    };
    let dir = PathBuf::from(path);
    fs::create_dir_all(&dir).unwrap();
    let mut gpu = Gpu::new().unwrap();
    for i in 0..42 {
        let mut g = Glass::default();
        for id in [i, 42 + i, 84 + i] {
            g.add(Dose::new(id, false)).unwrap()
        }
        for _ in 0..32 {
            g.animate(0.10)
        }
        g.rotate(13. * i as f32, 5.);
        let image = gpu.render(&g, W).unwrap();
        check(&image, W);
    }
    let mut g = Glass::default();
    for id in [16, 16, 16, 42, 42, 42] {
        g.add(Dose::new(id, false)).unwrap()
    }
    for _ in 0..60 {
        g.animate(0.1)
    }
    g.add(Dose::new(28, false)).unwrap();
    for _ in 0..55 {
        g.animate(0.008)
    }
    assert!(g.puddle > 0. && g.spill > 0.);
    let wet = gpu.render(&g, W).unwrap();
    fs::write(dir.join("spill-540-gpu.bgra"), &wet).unwrap();
    let mut dry = g.clone();
    dry.spill = 0.;
    dry.puddle = 0.;
    let clear = gpu.render(&dry, W).unwrap();
    let drops = wet
        .chunks_exact(4)
        .zip(clear.chunks_exact(4))
        .skip((H - 135) * W)
        .filter(|(p, q)| p[0] > p[2] && p[0] > q[0].saturating_add(32))
        .count();
    assert!(drops > 250, "overflow missing, only {drops} blue pixels");

    let f5 = sequence("f5", 32).pop().unwrap();
    let reference = gpu.render(&f5, W).unwrap();
    check(&reference, W);
    assert!(!gpu.frame.base.is_empty());
    assert!(gpu.render(&f5, W).unwrap() == reference);
    assert!(gpu.frame.base.is_empty(), "static head was uploaded twice");
    gpu.supersample = true;
    let ssaa = gpu.render(&f5, W).unwrap();
    check(&ssaa, W);
    assert!(ssaa != reference && mean_error(&reference, &ssaa, W) < 12.);
    for width in [642, 1108, 1536] {
        check(&gpu.render(&f5, width).unwrap(), width);
        check(&gpu.render(&g, width).unwrap(), width);
    }
    gpu.supersample = false;
    assert!(
        gpu.render(&f5, W).unwrap() == reference,
        "stale frame after camera change"
    );
    assert!(gpu.render(&g, W).unwrap() == wet, "stale glass after F5");
}

//! Отчёт по парному тесту. Запускать после завершения benchmark.exe.
//! Аргумент — папка с тремя файлами summary.json, INT4.jsonl и FP32.jsonl.
//! По умолчанию берётся каталог results рядом с исполняемым файлом.
//! Страница работает локально и не загружает шрифты или скрипты из сети.

use serde_json::Value;
use std::{
    collections::BTreeSet,
    env,
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const GROUPS: [(&str, &str, usize); 4] = [
    ("fleurs", "Исходная речь", 120),
    ("opus", "После Opus", 120),
    ("noise", "С шумом", 120),
    ("synth", "Синтез Piper", 12),
];

fn html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
fn number(x: f64, places: usize) -> String {
    format!("{x:.places$}").replace('.', ",")
}
fn percent(x: f64) -> String {
    format!("{} %", number(x, 2))
}
fn signed(x: f64) -> String {
    if x.abs() < 0.005 {
        "0,00".into()
    } else {
        format!("{}{}", if x < 0. { "−" } else { "+" }, number(x.abs(), 2))
    }
}
fn clock(s: f64) -> String {
    let t = s.round() as u64;
    format!("{} мин {:02} с", t / 60, t % 60)
}
fn ms(t: f64) -> String {
    format!("{} мс", number(1000. * t, 0))
}
fn median(mut t: Vec<f64>) -> f64 {
    t.sort_by(f64::total_cmp);
    (t[t.len() / 2] + t[(t.len() - 1) / 2]) * 0.5
}
fn checked(v: &Value, key: &str) -> Result<f64> {
    v[key]
        .as_f64()
        .filter(|x| x.is_finite())
        .ok_or_else(|| format!("В журнале отсутствует число «{key}».").into())
}
fn n(v: &Value, key: &str) -> f64 {
    v[key].as_f64().expect("Числа предварительно проверены")
}
fn s<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}
fn rows(path: &Path) -> Result<Vec<Value>> {
    Ok(fs::read_to_string(path)?
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(serde_json::from_str)
        .collect::<std::result::Result<_, _>>()?)
}
struct Pair {
    a: Value,
    b: Value,
}
impl Pair {
    fn edits(&self) -> (i64, i64) {
        (
            n(&self.a["score"], "edits") as i64,
            n(&self.b["score"], "edits") as i64,
        )
    }
    fn group(&self) -> &str {
        s(&self.a, "group")
    }
    fn winner(&self) -> &'static str {
        let (a, b) = self.edits();
        if a < b {
            "INT4"
        } else if b < a {
            "FP32"
        } else {
            "Поровну"
        }
    }
}
/// Выводить строки из разных прогонов опасно для интерпретации. Сверяем
/// порядок пар, длины, эталоны и основные агрегаты с отдельными журналами.
fn read_data(dir: &Path) -> Result<(Value, Vec<Pair>)> {
    let summary: Value = serde_json::from_str(&fs::read_to_string(dir.join("summary.json"))?)?;
    let a = rows(&dir.join("INT4.jsonl"))?;
    let b = rows(&dir.join("FP32.jsonl"))?;
    if a.len() != 372 || a.len() != b.len() {
        return Err("Нужны два полных журнала по 372 записи.".into());
    }
    let mut ids = BTreeSet::new();
    let mut pairs = Vec::new();
    for (x, y) in a.into_iter().zip(b) {
        if ["group", "file", "ref", "gender", "duration"]
            .iter()
            .any(|k| x[*k] != y[*k])
            || ["group", "file", "ref"].iter().any(|k| s(&x, k).is_empty())
            || !ids.insert((s(&x, "group").to_owned(), s(&x, "file").to_owned()))
        {
            return Err("Обнаружена повторная или несовпадающая пара.".into());
        }
        for r in [&x, &y] {
            if !r["text"].is_string() || checked(r, "time")? < 0. || checked(r, "duration")? <= 0. {
                return Err("Ошибка записи в журнале.".into());
            }
            for k in ["wer", "cer", "sub", "del", "ins", "edits", "words", "chars"] {
                checked(&r["score"], k)?;
            }
        }
        pairs.push(Pair { a: x, b: y });
    }
    for (key, _, expected) in GROUPS
        .into_iter()
        .chain([("MALE", "", 60), ("FEMALE", "", 60)])
    {
        let g = &summary[key];
        let set = pairs
            .iter()
            .filter(|p| p.group() == key || (p.group() == "fleurs" && s(&p.a, "gender") == key))
            .collect::<Vec<_>>();
        if set.len() != expected || checked(g, "n")? != expected as f64 {
            return Err(format!("Неполная группа {key}.").into());
        }
        for field in [
            "words",
            "chars",
            "delta",
            "low",
            "high",
            "wins_int4",
            "wins_fp32",
            "ties",
            "duration",
        ] {
            checked(g, field)?;
        }
        for model in ["int4", "fp32"] {
            let m = &g[model];
            for k in [
                "wer", "cer", "sub", "del", "ins", "exact", "time", "speed", "p50", "p95",
            ] {
                checked(m, k)?;
            }
            let mut duration = 0.;
            let mut errors = 0.;
            let mut seconds = 0.;
            let mut words = 0.;
            for p in &set {
                let r = if model == "int4" { &p.a } else { &p.b };
                duration += n(r, "duration");
                seconds += n(r, "time");
                errors += n(&r["score"], "edits");
                words += n(&r["score"], "words");
            }
            if words == 0.
                || words != n(g, "words")
                || (duration - n(g, "duration")).abs() > 0.0001
                || (seconds - n(m, "time")).abs() > 0.0001
                || (errors * 100. / words - n(m, "wer")).abs() > 0.0001
            {
                return Err(format!("Показатели {key} {model} не совпадают с журналом.").into());
            }
        }
    }
    for k in ["n", "int4_wer", "fp32_wer"] {
        checked(&summary["fleurs"]["no_numbers"], k)?;
    }
    let profile = summary["profile"]
        .as_array()
        .ok_or("Отсутствуют повторные замеры.")?;
    for model in ["INT4", "FP32"] {
        checked(&summary[model], "peak_mib")?;
        if !summary[model]["silence"].is_string() {
            return Err("Нет проверки тишины.".into());
        }
        let mut count = 0;
        for r in profile.iter().filter(|x| x["model"] == model) {
            checked(r, "load")?;
            checked(r, "first")?;
            if !r["times"]
                .as_array()
                .is_some_and(|v| v.len() == 5 && v.iter().all(Value::is_number))
            {
                return Err("Отсутствуют пять повторных замеров.".into());
            }
            count += 1;
        }
        if count != 3 {
            return Err(format!("Нужны три запуска {model}.").into());
        }
    }
    Ok((summary, pairs))
}

/// Текстовые поля всегда заключены в кавычки. Перед формулоподобным
/// значением ставим апостроф даже при ведущих пробелах и символах управления.
/// Числа сериализуем отдельно, только из проверенных числовых значений.
fn excel(raw: &str) -> String {
    let v: String = raw
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let test = v.trim_start_matches(|c: char| {
        c.is_whitespace()
            || matches!(c,'\u{feff}'|'\u{200b}'..='\u{200f}'|'\u{2060}'|'\u{202a}'..='\u{202e}')
    });
    let prefix = if test.starts_with(['=', '+', '-', '@', '＝', '＋', '－', '＠']) {
        "'"
    } else {
        ""
    };
    format!("\"{prefix}{}\"", v.replace('"', "\"\""))
}
fn csv(pairs: &[Pair]) -> String {
    let mut out = String::from(
        "\u{feff}Условие;Файл;Метка FLEURS;Длина аудио (с);Слов в эталоне;Символов в эталоне;Эталон;INT4 текст;FP32 текст;INT4 WER (%);FP32 WER (%);Разность FP32 минус INT4 (п.п.);INT4 CER (%);FP32 CER (%);INT4 ошибок;FP32 ошибок;INT4 замен;INT4 пропусков;INT4 вставок;FP32 замен;FP32 пропусков;FP32 вставок;INT4 время (с);FP32 время (с);Меньше ошибок\r\n",
    );
    for p in pairs {
        let (a, b) = (&p.a, &p.b);
        let (x, y) = (&a["score"], &b["score"]);
        let mut fields = vec![
            excel(p.group()),
            excel(s(a, "file")),
            excel(s(a, "gender")),
            number(n(a, "duration"), 6),
            x["words"].to_string(),
            x["chars"].to_string(),
            excel(s(a, "ref")),
            excel(s(a, "text")),
            excel(s(b, "text")),
        ];
        for value in [
            n(x, "wer"),
            n(y, "wer"),
            n(y, "wer") - n(x, "wer"),
            n(x, "cer"),
            n(y, "cer"),
        ] {
            fields.push(number(value, 6));
        }
        fields.extend([x["edits"].to_string(), y["edits"].to_string()]);
        for score in [x, y] {
            for k in ["sub", "del", "ins"] {
                fields.push(score[k].to_string());
            }
        }
        fields.extend([
            number(n(a, "time"), 8),
            number(n(b, "time"), 8),
            excel(p.winner()),
        ]);
        out.push_str(&fields.join(";"));
        out.push_str("\r\n");
    }
    out
}

const HEAD: &str = r##"<!doctype html>
<html lang="ru"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none';style-src 'unsafe-inline';base-uri 'none';form-action 'none'">
<title>teleGaz · TinyASR на русском · INT4 и FP32</title>
<style>
:root{--ink:#17263a;--navy:#192c49;--muted:#536379;--line:#dce2e8;--coral:#ff936d;--warm:#a43818;--paper:#fffefa;--soft:#f3f5f8}
*{box-sizing:border-box}body{margin:0;color:var(--ink);background:#e8ebef;font:16px/1.53 "Segoe UI",Arial,sans-serif;font-variant-numeric:tabular-nums}
main{width:min(1060px,100%);margin:28px auto;background:var(--paper);box-shadow:0 10px 32px #24364e14}
header,section,footer{padding:36px 6%}header{background:#15263e;color:white;position:relative;overflow:hidden}
header svg{position:absolute;width:34%;right:5.8%;top:30px;opacity:.94}
.brand,.kicker,small,.minor{font-size:.77rem;letter-spacing:.105em;text-transform:uppercase;font-weight:650}
.brand{color:#c3d2e7;display:flex;align-items:center;gap:14px}.brand b{font-size:1.04rem;letter-spacing:-.03em;color:white;text-transform:none}.brand i{height:16px;width:1px;background:#8192a8}.brand em{color:var(--coral);font-style:normal}
h1,h2,h3,p{margin:0}h1{font-size:clamp(2rem,4.2vw,3rem);line-height:1.13;letter-spacing:-.04em;margin:28px 0 14px;max-width:68%}
header p{font-size:1.03rem;color:#c6d3e2;max-width:67%}
.stats{border-top:1px solid #ffffff36;display:grid;grid-template-columns:repeat(3,1fr);margin-top:30px;padding-top:21px;gap:18px}
.stats strong{display:block;font-size:clamp(1.75rem,4vw,2.4rem);line-height:1.15;letter-spacing:-.04em;font-weight:620}.stats div:last-child strong{color:var(--coral)}
.stats span{font-size:.9rem;color:#d4deed;display:block;margin-top:5px}
.kicker{color:var(--warm);display:block;margin-bottom:6px}
h2{font-size:1.64rem;line-height:1.2;letter-spacing:-.026em;margin-bottom:11px}h3{font-size:1.06rem;margin:21px 0 5px}
p+p{margin-top:10px}p{max-width:82ch}.sub,figcaption,.note,footer{color:var(--muted);font-size:.9rem}
section+section{border-top:1px solid var(--line)}
.verdict{padding:23px 6%;background:#ffede3;border-left:5px solid var(--coral);line-height:1.5}
.verdict b{font-weight:690}.verdict p{max-width:none}
a{color:#254d79;text-decoration-color:#9cacc1;text-underline-offset:3px}
a:hover,a:focus{color:var(--warm)}.grid{display:grid;grid-template-columns:1fr 1fr;gap:30px}.grid>*{min-width:0}
.scroll{overflow-x:auto;margin:16px 0 10px}table{border-collapse:collapse;width:100%;font-size:.93rem;text-align:right;white-space:nowrap}
td,th{padding:10px 12px;border-bottom:1px solid var(--line);font-weight:400}
th:first-child,td:first-child{text-align:left;padding-left:4px}td:last-child,th:last-child{padding-right:4px}
thead th{font-weight:650;font-size:.81rem;color:#46566f;border-top:1px solid #aeb8c6;background:#f1f3f6}
tbody th{font-weight:600}tbody tr:hover{background:#f9f4ed}.best{font-weight:700}
.legend{display:flex;gap:18px;padding:0;align-items:center;margin-bottom:10px;font-size:.84rem;font-weight:600}
.swatch{display:inline-block;width:11px;height:11px;margin-right:6px;background:var(--navy);border-radius:2px}.swatch.b,.bar.b,.win.b{background:var(--coral)}
figure{margin:20px 0 0}.line{display:grid;grid-template-columns:132px 1fr 72px;align-items:center;gap:12px;padding:10px 0;border-top:1px solid var(--line);font-size:.89rem}
.line b{font-weight:630}.line b span{display:block;color:var(--muted);font-weight:400;font-size:.79rem}
.bars,.values{display:grid;gap:4px;line-height:16px}.values{text-align:right;font-size:.87rem;font-weight:620}.values span:nth-child(2){color:var(--warm)}
.bar{display:block;background:var(--navy);height:12px;border-radius:0 2px 2px 0}
.track{display:flex;align-items:center;background:#e8ebf0;height:16px}.wins{display:flex;height:13px;border-radius:3px;overflow:hidden;margin:12px 0 9px}.win{background:var(--navy)}.win.t{background:#c9d1da}.labels{display:flex;justify-content:space-between;font-size:.87rem;color:var(--muted);gap:8px;flex-wrap:wrap}
figcaption{margin-top:9px}.tight td,.tight th{padding-top:8px;padding-bottom:8px}
.callout{padding:15px 19px;background:var(--soft);margin-top:19px;border-left:3px solid #355078;font-size:.94rem}
details{margin-top:18px;border:1px solid var(--line);border-radius:5px;background:#fff}
summary{padding:13px 17px;cursor:pointer;font-weight:610;font-size:.94rem}summary::marker{color:var(--warm)}
details>div{padding:0 17px 15px}details[open] summary{background:#f1f4f7;margin-bottom:10px}details details{margin-top:8px}details p{max-width:none}
.sample{padding:17px 0 14px;border-top:1px solid var(--line);margin-top:15px;break-inside:avoid}
.cap{display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;font-size:.85rem;color:var(--muted);margin-bottom:10px}
.cap b{font-weight:640;color:var(--ink)}.sentence{display:grid;grid-template-columns:92px 1fr;gap:12px;margin:6px 0;font-size:.95rem}
.sentence span{overflow-wrap:anywhere}.sentence b{font-size:.87rem;line-height:1.7}.sentence:first-of-type{color:var(--muted)}
mark{background:#ffe0cc;padding:0 2px;border-radius:2px;color:#672b11}.minor{display:block;color:var(--muted);margin:22px 0 6px}
.method{font-size:.93rem}.method h3{margin-top:11px}.method p{color:#3f5066}.method .grid{margin-top:10px}
footer{padding-top:24px;padding-bottom:26px;background:#eff2f5;overflow-wrap:anywhere;font-size:.82rem}footer p{max-width:none}.foot{display:flex;gap:17px;flex-wrap:wrap;margin:15px 0 0;font-weight:620}
@media(max-width:780px){main{margin:0 auto}header,section,footer{padding:26px 5%}header svg{display:none}header p,h1{max-width:none}.grid{grid-template-columns:1fr;gap:7px}.stats{gap:12px}.stats strong{font-size:1.45rem}.stats span{font-size:.8rem}body{font-size:15px}.line{grid-template-columns:112px 1fr 62px;gap:8px}.sentence{grid-template-columns:70px 1fr;gap:5px}h2{font-size:1.4rem}.brand{font-size:.68rem;gap:9px}.verdict{padding:19px 5%}td,th{padding:9px 7px}}
@media(max-width:460px){.stats{grid-template-columns:1fr 1fr}.stats div:last-child{grid-column:span 2}.stats div:last-child strong,.stats div:last-child span{display:inline-block;vertical-align:baseline;margin-right:8px}.line{grid-template-columns:100px 1fr 60px}.sentence{display:block}.sentence b{display:block}}
@page{size:A4;margin:13mm}
@media print{*{print-color-adjust:exact;-webkit-print-color-adjust:exact}html,body{font-size:9pt;background:white}main{margin:0;width:100%;box-shadow:none}header{padding:4mm;background:white;color:var(--ink);border:1px solid var(--line)}header p,.brand,.brand b,.stats span{color:var(--muted)}.stats div:last-child strong,.brand em{color:var(--warm)}header svg{display:none}
h1{font-size:21pt;max-width:none;margin:11px 0 6px}header p{max-width:none}h2{font-size:15pt}h3{margin:12px 0 4px}h2,h3,.kicker{break-after:avoid}.stats{margin-top:10px;padding-top:9px;border-color:var(--line)}.stats strong{font-size:16pt}.verdict{padding:10px 14px}
section,footer{padding:4mm 1mm}.scroll{overflow:visible;margin:10px 0 5px}.grid{grid-template-columns:1fr 1fr;gap:14px}
td,th,.tight td,.tight th{padding:5px 6px}.line{grid-template-columns:105px 1fr 55px;padding:5px 0}
figure,table,.callout,.sample,footer{break-inside:avoid}figure{margin-top:10px}.sample{margin:8px 0 0;padding:8px 0}.sentence{grid-template-columns:63px 1fr;gap:6px}.callout{margin-top:10px;padding:9px 12px}.foot,details{display:none}.page{break-before:page;border-top:none}.method{font-size:9pt}footer{background:white;border-top:1px solid var(--line);padding:3mm 0}
}
</style></head><body><main>"##;

fn top(out: &mut String, d: &Value) {
    let g = &d["fleurs"];
    let (a, b) = (&g["int4"], &g["fp32"]);
    let mut wave = String::new();
    for (i, h) in [
        5, 11, 8, 19, 15, 32, 55, 33, 12, 17, 28, 44, 66, 79, 55, 29, 18, 8, 18, 34, 52, 43, 22,
        10, 7, 17, 36, 23, 11, 14, 7, 5,
    ]
    .iter()
    .enumerate()
    {
        let x = i * 10 + 5;
        let fill = if (10..=16).contains(&i) {
            "#ff936d"
        } else {
            "#7694b9"
        };
        write!(
            wave,
            r#"<path stroke="{fill}" d="M{x} {}v{}"/>"#,
            82 - h,
            2 * h
        )
        .unwrap();
    }
    write!(out,r#"<header>
    <div class="brand"><b>tele<em>Gaz</em></b><i></i>TinyASR · Русский язык</div>
    <svg aria-hidden="true" viewBox="0 0 320 164" stroke-width="5.6" stroke-linecap="round">{wave}</svg>
    <h1>INT4 и FP32 в распознавании речи</h1>
    <p>120 исходных записей FLEURS · {} · {} слов</p>
    <div class="stats"><div><strong>{}</strong><span>Ошибки в словах · INT4</span></div>
    <div><strong>{}</strong><span>Ошибки в словах · FP32</span></div>
    <div><strong>{} п. п.</strong><span>Разница WER · FP32 − INT4</span></div></div></header>"#,
    clock(n(g,"duration")),g["words"],percent(n(a,"wer")),percent(n(b,"wer")),signed(n(g,"delta"))).unwrap();
    let errors = |v: &Value| (n(v, "sub") + n(v, "ins") + n(v, "del")) as usize;
    let (ea, eb) = (errors(a), errors(b));
    let uncertain = n(g, "low") <= 0. && n(g, "high") >= 0.;
    let verdict = if uncertain && n(a, "speed") > n(b, "speed") {
        "Для повседневной расшифровки на этом ПК я бы оставил INT4."
    } else if n(g, "high") < 0. {
        "На исходной речи FP32 показала меньшую долю ошибок."
    } else if n(g, "low") > 0. {
        "На исходной речи INT4 показала меньшую долю ошибок."
    } else {
        "Выбор стоит проверить на своих голосовых сообщениях."
    };
    let explanation = if uncertain {
        "Доверительный интервал включает ноль. По этим фразам нельзя уверенно выбрать более точную модель."
    } else {
        "Доверительный интервал не захватывает ноль. Вывод относится только к этому набору фраз."
    };
    let (fast, slow, ratio) = if n(a, "time") < n(b, "time") {
        ("INT4", "FP32", n(b, "time") / n(a, "time"))
    } else {
        ("FP32", "INT4", n(a, "time") / n(b, "time"))
    };
    write!(out,r#"<div class="verdict"><p><b>{verdict}</b> На исходных записях INT4 допустила {ea} ошибок в словах, FP32 — {eb}. {explanation} При этом {fast} обработала записи в {} раза быстрее {slow}.</p></div>"#,number(ratio,2)).unwrap();
}

fn comparison(out: &mut String, d: &Value) {
    let g = &d["fleurs"];
    out.push_str(r#"<section><span class="kicker">01 &nbsp; / &nbsp; Качество</span><h2>Как меняется доля ошибок</h2>
    <p class="sub">WER показывает число замен, пропусков и вставок на 100 эталонных слов. Чем меньше, тем лучше.</p>
    <div class="grid"><figure><div class="legend"><span><i class="swatch"></i>INT4</span><span><i class="swatch b"></i>FP32</span></div>"#);
    let scale = GROUPS
        .iter()
        .flat_map(|(k, _, _)| [n(&d[k]["int4"], "wer"), n(&d[k]["fp32"], "wer")])
        .fold(1., f64::max);
    for (key, name, total) in GROUPS {
        let (a, b) = (n(&d[key]["int4"], "wer"), n(&d[key]["fp32"], "wer"));
        write!(out,r#"<div class="line"><b>{name}<span>{total} записей</span></b><div class="bars"><span class="track"><i class="bar" style="width:{:.2}%"></i></span><span class="track"><i class="bar b" style="width:{:.2}%"></i></span></div><div class="values"><span>{}</span><span>{}</span></div></div>"#,
            100.*a/scale,100.*b/scale,percent(a),percent(b)).unwrap();
    }
    out.push_str(r#"<figcaption>Opus и шум проверяли на тех же фразах. Синтетическая речь показана отдельно.</figcaption></figure>
    <div><h3>Разница WER, процентные пункты</h3>
    <div class="scroll"><table class="tight"><thead><tr><th>Условие</th><th>FP32 − INT4</th><th>95% интервал</th></tr></thead><tbody>"#);
    for (key, label, _) in GROUPS {
        let r = &d[key];
        write!(
            out,
            "<tr><th>{label}</th><td class=\"best\">{}</td><td>{} … {}</td></tr>",
            signed(n(r, "delta")),
            signed(n(r, "low")),
            signed(n(r, "high"))
        )
        .unwrap();
    }
    out.push_str(r#"</tbody></table></div><p class="note">Знак минус означает меньше ошибок у FP32, плюс — у INT4. Если интервал пересекает ноль, наблюдаемая разница может объясняться выбором фраз.</p>
    <p class="note">На 12 синтетических записях обе модели допустили одинаковое число ошибок в каждой паре. Это слишком маленькая проверка для вывода о равенстве моделей.</p></div></div>"#);
    write!(out,r#"<h3>У какой модели меньше ошибок в одной и той же записи</h3>
    <div class="wins" aria-hidden="true"><div class="win" style="width:{:.3}%"></div><div class="win t" style="width:{:.3}%"></div><div class="win b" style="width:{:.3}%"></div></div>
    <div class="labels"><b>INT4 · {}</b><span>Поровну · {}</span><b>FP32 · {}</b></div>
    <div class="scroll"><table class="tight"><thead><tr><th>Исходная речь</th><th>Замены</th><th>Пропуски</th><th>Вставки</th><th>Фразы без ошибок</th><th>CER</th></tr></thead><tbody>"#,
        n(g,"wins_int4")/1.2,n(g,"ties")/1.2,n(g,"wins_fp32")/1.2,g["wins_int4"],g["ties"],g["wins_fp32"]).unwrap();
    for model in ["int4", "fp32"] {
        let m = &g[model];
        write!(
            out,
            "<tr><th>{}</th><td>{}</td><td>{}</td><td>{}</td><td>{} из 120</td><td>{}</td></tr>",
            model.to_uppercase(),
            m["sub"],
            m["del"],
            m["ins"],
            m["exact"],
            percent(n(m, "cer"))
        )
        .unwrap();
    }
    let nn = &g["no_numbers"];
    write!(out,r#"</tbody></table></div>
    <p class="note">CER измеряет ошибки в символах без пробелов. Здесь тоже лучше меньшее значение. Равное число ошибок в паре не обязательно означает одинаковый текст.</p>
    <div class="callout"><b>Влияние записи чисел.</b> В эталонах встречаются и цифры, и слова. Если оставить только {} фраз без цифр, WER у INT4 составит {}, у FP32 — {}.</div>"#,
            nn["n"],percent(n(nn,"int4_wer")),percent(n(nn,"fp32_wer"))).unwrap();
    out.push_str(r#"<details><summary>Все условия и подгруппы FLEURS</summary><div>
    <div class="scroll"><table><thead><tr><th>Условие</th><th>Фраз</th><th>Слов</th><th>WER INT4</th><th>WER FP32</th><th>CER INT4</th><th>CER FP32</th><th>Без ошибок¹</th></tr></thead><tbody>"#);
    for (key, label, _) in GROUPS
        .into_iter()
        .chain([("FEMALE", "Женская речь", 60), ("MALE", "Мужская речь", 60)])
    {
        let g = &d[key];
        let (a, b) = (&g["int4"], &g["fp32"]);
        write!(out,"<tr><th>{label}</th><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{} / {}</td></tr>",g["n"],g["words"],percent(n(a,"wer")),percent(n(b,"wer")),percent(n(a,"cer")),percent(n(b,"cer")),a["exact"],b["exact"]).unwrap();
    }
    out.push_str(r#"</tbody></table></div><p class="note">¹ Число полностью верных фраз после нормализации, сначала INT4, затем FP32. Последние две строки относятся к исходным записям. Группы различаются текстами и не позволяют отделить влияние голоса от сложности фразы.</p></div></details></section>"#);
}

fn speed(out: &mut String, d: &Value, first: f64) {
    out.push_str(r#"<section class="page"><span class="kicker">02 &nbsp; / &nbsp; Производительность</span>
    <h2>Сколько времени занимает расшифровка</h2>
    <p class="sub">Windows 11 · Ryzen 5 7500F · 4 потока CPU · ширина поиска 4 · обе модели уже загружены</p>
    <div class="scroll"><table><thead><tr><th>Условие</th><th>Длина аудио</th><th>Время INT4</th><th>Время FP32</th><th>Скорость INT4</th><th>Скорость FP32</th></tr></thead><tbody>"#);
    for (key, label, _) in GROUPS {
        let r = &d[key];
        let (a, b) = (&r["int4"], &r["fp32"]);
        write!(out,"<tr><th>{label}</th><td>{}</td><td>{} с</td><td>{} с</td><td>{}×</td><td>{}×</td></tr>",clock(n(r,"duration")),number(n(a,"time"),2),number(n(b,"time"),2),number(n(a,"speed"),1),number(n(b,"speed"),1)).unwrap();
    }
    out.push_str(r#"</tbody></table></div><p class="note">Скорость показывает, сколько секунд записи модель обрабатывает за секунду. Больше — быстрее. Время чтения WAV, декодирования Opus и добавления шума исключено.</p>"#);
    let g = &d["fleurs"];
    let ram_a = n(&d["INT4"], "peak_mib");
    let ram_b = n(&d["FP32"], "peak_mib");
    write!(out,r#"<div class="grid"><div><h3>Память и объём файлов</h3>
    <div class="scroll"><table class="tight"><thead><tr><th>Ресурс</th><th>INT4</th><th>FP32</th></tr></thead>
    <tbody><tr><th>Пик памяти</th><td>{} МиБ</td><td>{} МиБ</td></tr>
    <tr><th>Файл модели</th><td>38,26 МБ</td><td>253,13 МБ</td></tr></tbody></table></div>
    <p class="note">Пиковый рабочий набор процесса Windows (RSS) включает модель, код и буферы. У каждой модели свой процесс. Размер TZF указан без общих компонентов.</p></div>
    <div><h3>Время на одну исходную запись</h3>
    <div class="scroll"><table class="tight"><thead><tr><th>Модель</th><th>Медиана</th><th>95-й процентиль</th></tr></thead>
    <tbody><tr><th>INT4</th><td>{}</td><td>{}</td></tr><tr><th>FP32</th><td>{}</td><td>{}</td></tr></tbody></table></div>
    <p class="note">Половина файлов обработана за время до медианы, 95 % — до второго порога. Файлы разной длины. Меньшее время предпочтительнее.</p></div></div>"#,
    number(ram_a,1),number(ram_b,1),ms(n(&g["int4"],"p50")),ms(n(&g["int4"],"p95")),ms(n(&g["fp32"],"p50")),ms(n(&g["fp32"],"p95"))).unwrap();
    write!(out,r#"<h3>Повторные запуски на одной фразе</h3><p class="sub">Запись 0001.wav длится {} с. Время ниже приведено отдельно для каждого этапа.</p>
    <div class="scroll"><table class="tight"><thead><tr><th>Модель</th><th>Загрузка</th><th>Первый проход</th><th>После прогрева</th><th>Диапазон после прогрева</th></tr></thead><tbody>"#,number(first,2)).unwrap();
    for model in ["INT4", "FP32"] {
        let runs: Vec<_> = d["profile"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|x| x["model"] == model)
            .collect();
        let mid = |k: &str| ms(median(runs.iter().map(|r| n(r, k)).collect()));
        let mut warm: Vec<_> = runs
            .iter()
            .flat_map(|x| x["times"].as_array().unwrap())
            .map(|x| x.as_f64().unwrap())
            .collect();
        warm.sort_by(f64::total_cmp);
        let (lo, hi) = (ms(warm[0]), ms(warm[warm.len() - 1]));
        write!(
            out,
            "<tr><th>{model}</th><td>{}</td><td>{}</td><td>{}</td><td>{lo} … {hi}</td></tr>",
            mid("load"),
            mid("first"),
            ms(median(warm))
        )
        .unwrap();
    }
    out.push_str(r#"</tbody></table></div><p class="note">Запуски двух версий чередовались. Для каждой показаны медианы трёх загрузок, трёх первых проходов и 15 повторов в памяти. Системный кэш диска не очищали. В основном тесте сначала прошла INT4, затем FP32. Фоновая нагрузка могла повлиять на скорость.</p>"#);
    let silent = |key: &str| {
        if s(&d[key], "silence").is_empty() {
            "пустой текст".to_owned()
        } else {
            html(s(&d[key], "silence"))
        }
    };
    write!(out,r#"<div class="callout"><b>Проверка на 30 секундах тишины.</b> INT4 вернула {}, FP32 — {}. Проверили один файл с нулевым уровнем сигнала.</div>"#,silent("INT4"),silent("FP32")).unwrap();
    out.push_str(r#"<details><summary>Время по файлам для каждого условия</summary><div><div class="scroll"><table><thead><tr><th>Условие</th><th>Медиана INT4</th><th>Медиана FP32</th><th>P95 INT4</th><th>P95 FP32</th></tr></thead><tbody>"#);
    for (key, label, _) in GROUPS {
        let (a, b) = (&d[key]["int4"], &d[key]["fp32"]);
        write!(
            out,
            "<tr><th>{label}</th><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            ms(n(a, "p50")),
            ms(n(b, "p50")),
            ms(n(a, "p95")),
            ms(n(b, "p95"))
        )
        .unwrap();
    }
    out.push_str("</tbody></table></div></div></details></section>");
}

/// Выделяем различающийся фрагмент двух гипотез между общими началом и концом.
/// Это визуальная подсказка. Подсчёт WER ведётся отдельно относительно эталона.
fn highlighted(a: &str, b: &str) -> (String, String) {
    let a: Vec<_> = a.split_whitespace().collect();
    let b: Vec<_> = b.split_whitespace().collect();
    let key = |s: &&str| {
        s.chars()
            .filter(|x| x.is_alphanumeric())
            .collect::<String>()
            .to_lowercase()
            .replace('ё', "е")
    };
    let start = a
        .iter()
        .zip(&b)
        .take_while(|(x, y)| key(x) == key(y))
        .count();
    let end = a[start..]
        .iter()
        .rev()
        .zip(b[start..].iter().rev())
        .take_while(|(x, y)| key(x) == key(y))
        .count();
    let line = |v: &[&str]| {
        let stop = v.len() - end;
        let mut pieces = vec![html(&v[..start].join(" "))];
        if start < stop {
            pieces.push(format!("<mark>{}</mark>", html(&v[start..stop].join(" "))));
        }
        pieces.push(html(&v[stop..].join(" ")));
        pieces.join(" ")
    };
    (line(&a), line(&b))
}
fn sample(out: &mut String, p: &Pair) {
    let (a, b) = highlighted(s(&p.a, "text"), s(&p.b, "text"));
    let (ea, eb) = p.edits();
    write!(out,r#"<article class="sample"><div class="cap"><b>{} · меньше ошибок у {}</b><span>Ошибок в словах &nbsp; INT4 {ea} &nbsp; / &nbsp; FP32 {eb}</span></div>
    <div class="sentence"><b>Эталон</b><span>{}</span></div><div class="sentence"><b><i class="swatch"></i>INT4</b><span>{a}</span></div>
    <div class="sentence"><b><i class="swatch b"></i>FP32</b><span>{b}</span></div></article>"#,html(s(&p.a,"file")),p.winner(),html(s(&p.a,"ref"))).unwrap();
}
fn examples(out: &mut String, pairs: &[Pair]) {
    out.push_str(r#"<section class="page"><span class="kicker">03 &nbsp; / &nbsp; Примеры</span><h2>Где расшифровки расходятся</h2>
    <p class="sub">Фрагменты живой речи из исходной выборки. Цветом выделена область различий между версиями. В ней могут встречаться и верные слова.</p>"#);
    let all: Vec<_> = pairs
        .iter()
        .filter(|p| p.group() == "fleurs" && p.winner() != "Поровну")
        .collect();
    // По одной короткой записи для каждой стороны. Предпочитаем наглядные
    // примеры без цифр и иностранных аббревиатур с разницей от двух ошибок.
    for model in ["INT4", "FP32"] {
        if let Some(p) = all.iter().filter(|p| p.winner() == model).min_by_key(|p| {
            let text = s(&p.a, "ref");
            let (x, y) = p.edits();
            (
                text.chars().any(|c| c.is_ascii_alphanumeric()),
                x.abs_diff(y) < 2,
                x.max(y) > 4,
                text.chars().count(),
            )
        }) {
            sample(out, p);
        }
    }
    write!(
        out,
        r#"<details><summary>Все исходные записи с разным числом ошибок · {}</summary><div>"#,
        all.len()
    )
    .unwrap();
    for p in all {
        sample(out, p);
    }
    out.push_str("</div></details></section>");
}

const END: &str = r##"<section class="method">
<span class="kicker">04 &nbsp; / &nbsp; Методика</span><h2>Что именно сравнивали</h2>
<div class="grid"><div>
<h3>Выборка</h3><p>Из 775 записей русского теста FLEURS взяли по 60 с метками FEMALE и MALE. Файлы отсортировали по исходному имени и пропустили повторные фразы. Это чтение вслух. Качество на спонтанных голосовых сообщениях может отличаться.</p>
<h3>Условия</h3><p>Формат входа — WAV, моно, 16 кГц, PCM16. Те же 120 записей отдельно пропустили через OGG Opus (libopus, режим VoIP, 16 кбит/с) и декодировали в WAV. В другом тесте к оригиналам добавили шум с отношением сигнал/шум около 10 дБ по всей дорожке, включая паузы.</p>
<p>Ещё 12 фраз озвучили два голоса Piper, по шесть на каждый. Всего проверили 372 пары. Варианты одной записи нельзя считать независимыми фразами.</p>
</div><div>
<h3>Подсчёт ошибок</h3><p>Игнорировали регистр и ударения, приравняли «ё» к «е». Знаки препинания и дефисы разделяют слова. Числа не приводили к единой записи. Сумму ошибок по всем фразам делили на общее число слов или символов в эталонах.</p>
<h3>Парное сравнение</h3><p>Для каждого условия 10 000 раз выбирали фразы с возвращением. В каждом повторе обе модели оценивали на одних и тех же фразах. Границы 95% интервала — процентили 2,5 и 97,5 для разницы WER.</p>
<p>Единица выборки — целая фраза. Для каждого условия фраза встречается один раз. Идентификаторы дикторов неизвестны. Зависимость записей одного человека может сужать полученный интервал. Дополнительные условия носят исследовательский характер.</p>
</div></div>
<details><summary>Модели и воспроизводимость</summary><div>
<p>Обе версии работают на CPU через один движок Telegram TinyASR с русским языком, Silero VAD и tinypar. Используется пакет en-ru-uk. В файле INT4 встречаются также тензоры INT8 и FP32. У полной версии 794 тензора распознавания взяты из оригинальных весов FP32, ещё 11 тензоров детектора конца реплики опубликованы в деквантованном виде.</p>
<p>Исходный файл весов занимает 264,89 МБ. Для запуска пропущены четыре вспомогательные проекции обучения. Сравнение двух опубликованных версий само по себе не доказывает, что все различия вызваны только разрядностью.</p>
<p>Сводные показатели доступны в summary.json. В Pairs.csv каждой паре соответствует строка с эталоном, обоими текстами, временем и ошибками. Журналы INT4.jsonl и FP32.jsonl сохраняют данные по каждой записи.</p>
</div></details></section>
<footer>
<p><b>Данные.</b> A. Conneau и соавт. (2022), <a href="https://arxiv.org/abs/2205.12446">FLEURS</a> ·
<a href="https://huggingface.co/datasets/google/fleurs/tree/70bb2e84b976b7e960aa89f1c648e09c59f894dd/data/ru_ru">Google, ru_ru, test</a> ·
<a href="https://creativecommons.org/licenses/by/4.0/">CC BY 4.0</a>. Аудио преобразовано в PCM16. В примерах расшифровок добавлено выделение.</p>
<p><b>Модели.</b> <a href="https://huggingface.co/TelegramMessenger/TinyASR/tree/0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239">Telegram TinyASR</a> ·
<a href="https://github.com/dkaraush/tinyasr">Библиотека Rust</a> ·
<a href="https://huggingface.co/rhasspy/piper-voices/tree/main/ru/ru_RU">Piper, Dmitri и Natasha</a> ·
<a href="https://github.com/OHF-Voice/voice-datasets">OHF-Voice</a> · <a href="http://dataset.sova.ai/SOVA-TTS/natasha">SOVA TTS</a>.</p>
<div class="foot"><a href="Pairs.csv" download>Все 372 пары в CSV</a><a href="summary.json">Итоговые показатели</a><a href="INT4.jsonl">Журнал INT4</a><a href="FP32.jsonl">Журнал FP32</a></div>
</footer></main></body></html>"##;

fn run() -> Result<()> {
    let mut args = env::args_os().skip(1);
    let arg = args.next();
    if args.next().is_some() {
        return Err("Укажите только одну папку с результатами.".into());
    }
    let path = match arg {
        None => env::current_exe()?
            .parent()
            .ok_or("Нет папки программы.")?
            .join("results"),
        Some(v) if v == "--help" || v == "-h" => {
            println!(
                "report.exe [DIR_RESULTS]\nПо умолчанию используются результаты из папки results рядом с report.exe."
            );
            return Ok(());
        }
        Some(v) => PathBuf::from(v),
    };
    let (data, pairs) = read_data(&path)?;
    let first = pairs
        .iter()
        .find(|p| p.group() == "fleurs" && s(&p.a, "file") == "0001.wav")
        .ok_or("Нет записи прогрева.")?;
    let mut out = String::from(HEAD);
    top(&mut out, &data);
    comparison(&mut out, &data);
    speed(&mut out, &data, n(&first.a, "duration"));
    examples(&mut out, &pairs);
    out.push_str(END);
    fs::write(path.join("Pairs.csv"), csv(&pairs))?;
    fs::write(path.join("Benchmark.html"), out)?;
    println!(
        "Готовы Benchmark.html и Pairs.csv в папке «{}».",
        path.display()
    );
    Ok(())
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Не удалось составить отчёт. {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn safe_csv() {
        for value in ["=X", "+100", "-22", " @cmd", "\t=2+2", "\u{feff}－B"] {
            assert!(excel(value).starts_with("\"'"));
        }
        assert_eq!(excel("слово; \"тест\""), "\"слово; \"\"тест\"\"\"");
    }
    #[test]
    fn safe_html() {
        assert_eq!(html("<b>\"&'"), "&lt;b&gt;&quot;&amp;&#39;");
    }
}

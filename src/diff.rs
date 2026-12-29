//! Подсветка расхождений в двух расшифровках. Внутренние ключи нужны только
//! для сравнения. Все позиции измеряются в байтах исходных строк UTF-8.

use std::collections::HashMap;
use std::ops::Range;

struct Word {
    key: String,
    span: Range<usize>,
}

/// Пунктуация служит границей между словами. Учитываем также разложенные
/// формы русских букв, чтобы «е» с двумя точками и «ё» давали одинаковый ключ.
fn words(text: &str) -> Vec<Word> {
    let mut result = Vec::new();
    let mut key = String::new();
    let mut start = 0;
    for (i, c) in text.char_indices() {
        if c.is_alphanumeric() {
            if key.is_empty() {
                start = i;
            }
            key.extend(c.to_lowercase().map(|x| if x == 'ё' { 'е' } else { x }));
        } else if c == '\u{306}' && key.ends_with('и') {
            key.pop();
            key.push('й');
        } else if !matches!(c, '\u{300}' | '\u{301}' | '\u{308}') && !key.is_empty() {
            result.push(Word {
                key: std::mem::take(&mut key),
                span: start..i,
            });
        }
    }
    if !key.is_empty() {
        result.push(Word {
            key,
            span: start..text.len(),
        });
    }
    result
}

type Marks = [Vec<Range<usize>>; 2];

/// Ограничиваем таблицу LCS примерно одним мегабайтом. Для длинных записей
/// это максимальный расход на любой отдельный участок между опорными словами.
const MAX_CELLS: usize = 256_000;

fn small(a: &[Word], b: &[Word]) -> bool {
    (a.len() + 1).saturating_mul(b.len() + 1) <= MAX_CELLS
}

/// Длины максимальных общих подпоследовательностей для всех пар суффиксов.
/// Обратное заполнение позволяет пройти строки вперёд и сохранить порядок
/// диапазонов даже при повторах одного и того же слова.
fn exact(a: &[Word], b: &[Word], marks: &mut Marks) {
    let width = b.len() + 1;
    let mut table = vec![0u32; (a.len() + 1) * width];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            let p = i * width + j;
            table[p] = if a[i].key == b[j].key {
                table[p + width + 1] + 1
            } else {
                table[p + width].max(table[p + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        let p = i * width + j;
        if a[i].key == b[j].key {
            i += 1;
            j += 1;
        } else if table[p + width] >= table[p + 1] {
            marks[0].push(a[i].span.clone());
            i += 1;
        } else {
            marks[1].push(b[j].span.clone());
            j += 1;
        }
    }
    add(&a[i..], &b[j..], marks);
}

fn add(a: &[Word], b: &[Word], marks: &mut Marks) {
    marks[0].extend(a.iter().map(|w| w.span.clone()));
    marks[1].extend(b.iter().map(|w| w.span.clone()));
}

/// В очень длинном отрывке с повторениями ищем ближайшее совпадение только
/// на 24 слова вперёд. Если обе версии продолжаются одинаково после одной
/// замены, не пытаемся принять эту замену за вставку знакомого слова.
fn nearby(mut a: &[Word], mut b: &[Word], marks: &mut Marks) {
    while !a.is_empty() && !b.is_empty() {
        if a[0].key == b[0].key {
            a = &a[1..];
            b = &b[1..];
            continue;
        }
        let (mut x, mut y) = (1, 1);
        if a.len() > 1 && b.len() > 1 && a[1].key != b[1].key {
            for k in 1..=24 {
                if a.get(k).is_some_and(|w| w.key == b[0].key) {
                    (x, y) = (k, 0);
                    break;
                }
                if b.get(k).is_some_and(|w| w.key == a[0].key) {
                    (x, y) = (0, k);
                    break;
                }
            }
        }
        add(&a[..x], &b[..y], marks);
        a = &a[x..];
        b = &b[y..];
    }
    add(a, b, marks);
}

/// Оставляем только те слова, которые встречаются в каждой версии ровно
/// один раз. Из этих пар выбираем самую длинную цепочку в одинаковом порядке.
/// Поиск с двоичным делением даёт O(n log n) времени и O(n) памяти.
fn anchors(a: &[Word], b: &[Word]) -> Vec<(usize, usize)> {
    fn index(seq: &[Word]) -> HashMap<&str, Option<usize>> {
        let mut map = HashMap::new();
        for (i, word) in seq.iter().enumerate() {
            map.entry(word.key.as_str())
                .and_modify(|p| *p = None)
                .or_insert(Some(i));
        }
        map
    }
    let (left, right) = (index(a), index(b));
    let mut nodes: Vec<(usize, usize, Option<usize>)> = Vec::new();
    let mut tails: Vec<usize> = Vec::new();
    for (i, word) in a.iter().enumerate() {
        if left[word.key.as_str()].is_none() {
            continue;
        }
        let Some(&Some(j)) = right.get(word.key.as_str()) else {
            continue;
        };
        let k = tails.partition_point(|&p| nodes[p].1 < j);
        let prev = k.checked_sub(1).map(|p| tails[p]);
        let node = nodes.len();
        nodes.push((i, j, prev));
        if k == tails.len() {
            tails.push(node);
        } else {
            tails[k] = node;
        }
    }
    let mut chain = Vec::with_capacity(tails.len());
    let mut cursor = tails.last().copied();
    while let Some(p) = cursor {
        let (i, j, prev) = nodes[p];
        chain.push((i, j));
        cursor = prev;
    }
    chain.reverse();
    chain
}

fn compare(mut a: &[Word], mut b: &[Word], marks: &mut Marks, split: bool) {
    while !a.is_empty() && !b.is_empty() && a[0].key == b[0].key {
        a = &a[1..];
        b = &b[1..];
    }
    while !a.is_empty() && !b.is_empty() && a[a.len() - 1].key == b[b.len() - 1].key {
        a = &a[..a.len() - 1];
        b = &b[..b.len() - 1];
    }
    if a.is_empty() || b.is_empty() {
        add(a, b, marks);
    } else if small(a, b) {
        exact(a, b, marks);
    } else if split {
        // Делим ровно один раз, чтобы глубина стека не зависела от длины текста.
        let (mut x, mut y) = (0, 0);
        for (i, j) in anchors(a, b) {
            compare(&a[x..i], &b[y..j], marks, false);
            (x, y) = (i + 1, j + 1);
        }
        compare(&a[x..], &b[y..], marks, false);
    } else {
        nearby(a, b, marks);
    }
}

/// Для каждого текста возвращает упорядоченные непересекающиеся диапазоны
/// отличающихся слов, пригодные для индексирования исходного &str.
/// При вставке выделяем только добавленные слова в соответствующей версии.
pub fn ranges(a: &str, b: &str) -> [Vec<Range<usize>>; 2] {
    let mut marks = [Vec::new(), Vec::new()];
    compare(&words(a), &words(b), &mut marks, true);
    marks
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snippets<'a>(s: &'a str, spans: &[Range<usize>]) -> Vec<&'a str> {
        assert!(spans.windows(2).all(|p| p[0].end <= p[1].start));
        spans.iter().map(|r| &s[r.clone()]).collect()
    }

    #[test]
    fn normalize() {
        assert_eq!(
            ranges("Ёж, по-мо́ему, мой!", "е\u{308}ж ПО моему мои\u{306}"),
            [Vec::<Range<usize>>::new(), Vec::<Range<usize>>::new()]
        );
        assert_eq!(
            ranges("", "…?!"),
            [Vec::<Range<usize>>::new(), Vec::<Range<usize>>::new()]
        );
    }

    #[test]
    fn utf8_offsets() {
        let (a, b) = ("🎤 Быстрый ёж шёл в парк.", "Маленький еж уже шёл домой!");
        let [x, y] = ranges(a, b);
        assert_eq!(snippets(a, &x), ["Быстрый", "в", "парк"]);
        assert_eq!(snippets(b, &y), ["Маленький", "уже", "домой"]);
        let [x, y] = ranges("", "один, два");
        assert!(x.is_empty());
        assert_eq!(snippets("один, два", &y), ["один", "два"]);
    }

    #[test]
    fn long_texts() {
        let body = "то же слово ".repeat(10_000);
        let a = format!("слева {body} якорь {body} конец");
        let b = format!("справа {body} якорь {body} финиш");
        let [x, y] = ranges(&a, &b);
        assert_eq!(snippets(&a, &x), ["слева", "конец"]);
        assert_eq!(snippets(&b, &y), ["справа", "финиш"]);
        let [x, y] = ranges(&"да ".repeat(2_000), &"нет ".repeat(2_000));
        assert_eq!((x.len(), y.len()), (2000, 2000));
    }
}

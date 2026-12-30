//! Порядок задаёт постоянный номер ингредиента в рецепте. Меняем подписи
//! при отрисовке, чтобы у сохранённого микса не было «родного» языка.
use crate::i18n::tr;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Shape {
    Soda,
    Syrup,
    Ice,
    Shard,
    Citrus,
    Kiwi,
    Berry,
    Cherry,
    Pearl,
    Leaf,
    Cube,
    Star,
    Rainbow,
    Puff,
    Scoop,
    Heart,
    Bean,
    Crystal,
}

#[derive(Clone, Copy, Debug)]
pub struct Item {
    names: [&'static str; 2],
    pub color: u32,
    pub shape: Shape,
}
impl Item {
    pub fn name(&self) -> &'static str {
        tr(self.names[0], self.names[1])
    }
}

macro_rules! item {
    ($ru:literal, $en:literal, $hex:literal, $shape:ident) => {
        Item {
            names: [$ru, $en],
            color: $hex,
            shape: Shape::$shape,
        }
    };
}

#[rustfmt::skip]
pub const STOCK: [[Item;42];3] = [
    [
        item!("Coca-Cola", "Coca-Cola", 0x682214, Soda),
        item!("Sprite", "Sprite", 0xd4f5c2, Soda),
        item!("Fanta Orange", "Fanta Orange", 0xff8914, Soda),
        item!("Pepsi", "Pepsi", 0x471b19, Soda),
        item!("Dr Pepper", "Dr Pepper", 0x782132, Soda),
        item!("Mountain Dew", "Mountain Dew", 0xc0ef3a, Soda),
        item!("7UP", "7UP", 0xc6ffe9, Soda),
        item!("Вишнёвая кола", "Cherry cola", 0xb41d4f, Soda),
        item!("Ванильная кола", "Vanilla cola", 0x884629, Soda),
        item!("Байкал", "Baikal", 0x76401e, Soda),
        item!("Тархун", "Tarragon", 0x17c971, Soda),
        item!("Дюшес", "Duchess pear", 0xe8ce49, Soda),
        item!("Буратино", "Buratino", 0xf7c24b, Soda),
        item!("Саяны", "Sayany", 0xbd7b24, Soda),
        item!("Крем-сода", "Cream soda", 0xffd993, Soda),
        item!("Грушевый лимонад", "Pear lemonade", 0xd0da68, Soda),
        item!("Клубничная сода", "Strawberry fizz", 0xff486c, Soda),
        item!("Розовый лимонад", "Pink lemonade", 0xff9fb3, Soda),
        item!("Имбирный эль", "Ginger ale", 0xe09a25, Soda),
        item!("Персиковый чай", "Peach iced tea", 0xf9a549, Soda),
        item!("Каркаде", "Hibiscus tea", 0xb11850, Soda),
        item!("Личи", "Lychee", 0xffdeeb, Soda),
        item!("Яблочная сода", "Apple pop", 0x93d942, Soda),
        item!("Квас", "Kvass", 0x9c4c1b, Soda),
        item!("Манго-маракуйя", "Mango passion", 0xffb60c, Soda),
        item!("Ананас", "Pineapple", 0xffe84a, Soda),
        item!("Виноград", "Grape pop", 0x8042cb, Soda),
        item!("Грейпфрут", "Grapefruit", 0xff806d, Soda),
        item!("Голубая лагуна", "Blue lagoon", 0x13baf8, Soda),
        item!("Ягодный тоник", "Berry tonic", 0xd439b3, Soda),
        item!("Арбуз", "Watermelon", 0xfe4b52, Soda),
        item!("Юдзу", "Yuzu", 0xfdf372, Soda),
        item!("Лаймовый тоник", "Lime tonic", 0x6fd385, Soda),
        item!("Кокосовая вода", "Coconut water", 0xd2f3ff, Soda),
        item!("Мандарин", "Mandarin", 0xfc640b, Soda),
        item!("Вишня", "Sour cherry", 0xe5104b, Soda),
        item!("Дыня", "Melon", 0xaddf85, Soda),
        item!("Матча", "Matcha", 0x83b554, Soda),
        item!("Огуречный тоник", "Cucumber tonic", 0x4acf97, Soda),
        item!("Мохито", "Mint mojito", 0x48ebae, Soda),
        item!("Содовая", "Sparkling water", 0x9be2fc, Soda),
        item!("Северное сияние", "Northern lights", 0x7363ff, Soda),
    ],
    [
        item!("Гренадин", "Grenadine", 0xd00a38, Syrup),
        item!("Блю кюрасао", "Blue curaçao", 0x0041dc, Syrup),
        item!("Карамель", "Caramel", 0xd47b13, Syrup),
        item!("Ваниль", "Vanilla", 0xfee1a0, Syrup),
        item!("Мята", "Mint", 0x11cd7d, Syrup),
        item!("Клубника", "Strawberry", 0xff285c, Syrup),
        item!("Малина", "Raspberry", 0xda0659, Syrup),
        item!("Вишня", "Cherry", 0xab0934, Syrup),
        item!("Ежевика", "Blackberry", 0x531172, Syrup),
        item!("Лаванда", "Lavender", 0x9d70fa, Syrup),
        item!("Лимон", "Lemon", 0xffea0e, Syrup),
        item!("Лайм", "Lime", 0x96de19, Syrup),
        item!("Клюква", "Cranberry", 0xaf1739, Syrup),
        item!("Чёрная смородина", "Blackcurrant", 0x530f66, Syrup),
        item!("Черника", "Bilberry", 0x36208c, Syrup),
        item!("Голубика", "Blueberry", 0x5759df, Syrup),
        item!("Манго", "Mango", 0xff9609, Syrup),
        item!("Маракуйя", "Passion fruit", 0xffbe13, Syrup),
        item!("Личи", "Lychee", 0xffd3da, Syrup),
        item!("Абрикос", "Apricot", 0xff9c40, Syrup),
        item!("Персик", "Peach", 0xff8776, Syrup),
        item!("Фиалка", "Violet", 0x6725d0, Syrup),
        item!("Кокос", "Coconut", 0xf3ffff, Syrup),
        item!("Банан", "Banana", 0xffe550, Syrup),
        item!("Солёная карамель", "Salted caramel", 0xb7681c, Syrup),
        item!("Миндаль", "Almond", 0xecb980, Syrup),
        item!("Корица", "Cinnamon", 0xa3441b, Syrup),
        item!("Попкорн", "Popcorn", 0xffcd5a, Syrup),
        item!("Сахарная вата", "Cotton candy", 0xff89e3, Syrup),
        item!("Бабл-гам", "Bubble gum", 0xfd59af, Syrup),
        item!("Кленовый сироп", "Maple", 0xae511a, Syrup),
        item!("Шоколад", "Chocolate", 0x612b15, Syrup),
        item!("Имбирь", "Ginger", 0xf39a1e, Syrup),
        item!("Гранат", "Pomegranate", 0xb1112e, Syrup),
        item!("Роза", "Rose", 0xff638b, Syrup),
        item!("Фисташка", "Pistachio", 0x86bb67, Syrup),
        item!("Ириска", "Butterscotch", 0xee8a31, Syrup),
        item!("Мёд", "Honey", 0xf9a719, Syrup),
        item!("Солёный огурец", "Pickle", 0x72a921, Syrup),
        item!("Драконий фрукт", "Dragon fruit", 0xf01da9, Syrup),
        item!("Кактус", "Cactus", 0x2abf87, Syrup),
        item!("Космос", "Cosmic dust", 0x4737ed, Syrup),
    ],
    [
        item!("Лёд", "Ice cubes", 0xd5faff, Ice),
        item!("Колотый лёд", "Crushed ice", 0xb4eaff, Shard),
        item!("Лимон", "Lemon wheel", 0xffdc38, Citrus),
        item!("Лайм", "Lime wheel", 0xa5ed34, Citrus),
        item!("Апельсин", "Orange wheel", 0xff8a15, Citrus),
        item!("Грейпфрут", "Grapefruit", 0xff7360, Citrus),
        item!("Клубника", "Strawberry", 0xfb2541, Berry),
        item!("Вишенка", "Cocktail cherry", 0xda0738, Cherry),
        item!("Малина", "Raspberry", 0xf6206a, Berry),
        item!("Черника", "Bilberry", 0x5645a5, Berry),
        item!("Голубика", "Blueberry", 0x404cac, Pearl),
        item!("Мята", "Mint leaves", 0x31d173, Leaf),
        item!("Базилик", "Basil", 0x58af35, Leaf),
        item!("Розмарин", "Rosemary", 0x188550, Leaf),
        item!("Лепестки роз", "Rose petals", 0xfe7ea2, Leaf),
        item!("Ананас", "Pineapple chunks", 0xffcd36, Cube),
        item!("Манго", "Mango chunks", 0xff9512, Cube),
        item!("Арбуз", "Watermelon", 0xff3e47, Cube),
        item!("Киви", "Kiwi", 0x8edb32, Kiwi),
        item!("Карамбола", "Star fruit", 0xf5ec47, Star),
        item!("Огурец", "Cucumber", 0x7dde61, Kiwi),
        item!("Виноград", "Grapes", 0x9247d6, Cherry),
        item!("Зелёный виноград", "Green grapes", 0xade453, Cherry),
        item!("Тапиока", "Tapioca pearls", 0x3a1c26, Pearl),
        item!("Боба манго", "Mango boba", 0xff9d1c, Pearl),
        item!("Боба личи", "Lychee boba", 0xf1cbeb, Pearl),
        item!("Боба клубника", "Strawberry boba", 0xf22048, Pearl),
        item!("Желе алоэ", "Aloe jelly", 0xbafaa9, Cube),
        item!("Желе кокос", "Coconut jelly", 0xfff9f1, Cube),
        item!("Желе черника", "Blueberry jelly", 0x5630be, Cube),
        item!("Радужное желе", "Rainbow jelly", 0xfa54ad, Rainbow),
        item!("Зефирки", "Marshmallows", 0xffe4e9, Puff),
        item!("Ванильный пломбир", "Vanilla ice cream", 0xfff1c8, Scoop),
        item!("Шоколадный шарик", "Chocolate scoop", 0x985536, Scoop),
        item!("Фисташковый шарик", "Pistachio scoop", 0xacd26f, Scoop),
        item!("Сливки", "Whipped cream", 0xfff4e8, Puff),
        item!("Мармеладные звёзды", "Gummy stars", 0xff686c, Star),
        item!("Ледяное сердце", "Ice heart", 0xff5798, Heart),
        item!("Кокосовые хлопья", "Coconut flakes", 0xfff4d9, Shard),
        item!("Кофейные зёрна", "Coffee beans", 0x653323, Bean),
        item!("Гранатовые зёрна", "Pomegranate seeds", 0xdd1041, Pearl),
        item!("Хрустальный лёд", "Crystal ice", 0x91ecff, Crystal),
    ],
];

pub fn item(id: usize) -> Item {
    STOCK[id / 42][id % 42]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_three_shelves_have_42_unique_items_in_each_language() {
        for shelf in STOCK {
            for lang in 0..=1 {
                let names: std::collections::BTreeSet<_> =
                    shelf.iter().map(|v| v.names[lang]).collect();
                assert!(!names.contains(""));
                assert_eq!(names.len(), 42);
            }
        }
    }
}

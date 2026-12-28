//! Base SINTÉTICA para probar la interfaz: cargo run -p data --example demo -- <carpeta> [partidas]
use data::*;
use model::*;

const CHAMPS: [[u32; 10]; 5] = [
    [54, 86, 122, 266, 24, 58, 114, 92, 516, 164], [64, 11, 121, 60, 254, 113, 59, 234, 104, 20], [103, 157, 238, 61, 4, 7, 1, 134, 112, 45],
    [222, 51, 81, 22, 145, 202, 236, 119, 21, 96], [412, 53, 89, 111, 117, 40, 267, 555, 497, 25],
];

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let dir = std::path::Path::new(a.first().expect("falta la carpeta"));
    let n: usize = a.get(1).and_then(|x| x.parse().ok()).unwrap_or(9000);
    std::fs::create_dir_all(dir).unwrap();
    let mut db = Db::open(&dir.join("draftero.sqlite")).unwrap();
    let mut x = 88172645463325252u64;
    let mut rnd = move || { x ^= x << 13; x ^= x >> 7; x ^= x << 17; x };
    for g in 0..n {
        let mut parts = vec![];
        let mut edge = 0i64;
        for (r, role) in Role::ALL.into_iter().enumerate() {
            let i = (rnd() % 10) as usize;
            let j = (i + 1 + (rnd() % 9) as usize) % 10;
            // Efecto inventado: el vecino "siguiente" gana al anterior.
            edge += if (j + 10 - i) % 10 < 5 { 25 } else { -25 };
            for (team, c) in [(0u8, i), (1, j)] {
                let alt = rnd() % 4 == 0;
                parts.push(Part {
                    team, role: Some(role), champion: CHAMPS[r][c], spells: if r == 1 { [4, 11] } else if r == 3 { [4, 7] } else { [4, 14] },
                    runes: if alt { Runes { primary_style: 8200, sub_style: 8300, perks: vec![8229, 8226, 8210, 8237, 8345, 8347, 5008, 5008, 5001] } }
                        else { Runes { primary_style: 8100, sub_style: 8200, perks: vec![8112, 8139, 8140, 8135, 8210, 8237, 5008, 5008, 5001] } },
                    items: if rnd() % 3 == 0 { vec![6655, 3157, 4645, 3089, 3135] } else { vec![6655, 4645, 3157, 3089, 3102] },
                    ordered: true, boots: Some(3020), starter: vec![1056, 2003, 2003], skills: vec![1, 3, 2, 1, 1, 4, 1, 3, 1, 3, 4, 3, 3, 2, 2, 4, 2, 2],
                });
            }
        }
        let blue_win = (rnd() % 1000) as i64 % 1000 < 500 + edge;
        db.insert_match(&MatchRow { id: format!("DEMO_{g}"), patch: "16.24".into(), created: g as i64, blue_win, parts }).unwrap();
    }
    db.set_setting("settings", r#"{"role":"MIDDLE","pool":[103,61,4,134],"platforms":["LA1","LA2"],"flashOnF":true,"collect":true}"#).unwrap();
    for (i, c) in [103u32, 61, 103, 4].into_iter().enumerate() {
        db.add_game(&PlayedGame { id: i as u64 + 1, champion: c, role: Some(Role::Middle), win: i % 2 == 0, note: if i == 0 { "Rotar antes al dragón".into() } else { String::new() }, at: 1_797_000_000 + i as i64 * 86_400 }).unwrap();
    }
    println!("{n} partidas de demostración");
}

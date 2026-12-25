//! Prints a zone's localized strings, `KEY<tab>text`, sorted.
//! `zone_strings <zone.ff>...`

fn main() {
    for path in std::env::args().skip(1) {
        match asset_game::load_localize_catalog_in_lane(std::path::Path::new(&path)) {
            Ok(catalog) => {
                let mut rows: Vec<_> = catalog.iter().collect();
                rows.sort_unstable();
                for (key, text) in rows {
                    println!("{key}\t{}", text.replace('\n', "\\n"));
                }
            }
            Err(error) => eprintln!("{path}: {error}"),
        }
    }
}

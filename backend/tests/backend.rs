use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use teamarness_generated_package_backend::{
    Algorithm, CELL_COUNT, GENERATOR_VERSION, GeneratedBackend, Palette, Recipe,
};

#[test]
fn accepts_all_algorithms_and_palettes() {
    for algorithm in ["waves", "ripples", "spiral", "patchwork"] {
        for palette in ["garden", "ocean", "moon", "fruit"] {
            assert!(
                Recipe::parse(algorithm, palette).is_ok(),
                "{algorithm}/{palette}"
            );
        }
    }
}

#[test]
fn rejects_unknown_algorithm_or_palette() {
    assert!(Recipe::parse("static", "garden").is_err());
    assert!(Recipe::parse("waves", "forest").is_err());
}

#[test]
fn equal_recipes_and_seeds_have_equal_cells() {
    let backend = GeneratedBackend::default();
    let recipe = Recipe::new(Algorithm::Waves, Palette::Garden);
    let first = backend.generate_with_seed(recipe, 1234);
    let second = backend.generate_with_seed(recipe, 1234);

    assert_eq!(first.cells, second.cells);
    assert_eq!(first.generator_version, GENERATOR_VERSION);
}

#[test]
fn generations_use_fresh_seeds() {
    let backend = GeneratedBackend::default();
    let first = backend.generate(Recipe::new(Algorithm::Spiral, Palette::Moon));
    let second = backend.generate(Recipe::new(Algorithm::Spiral, Palette::Moon));

    assert_ne!(first.seed, second.seed);
    assert_ne!(first.cells, second.cells);
}

#[test]
fn different_seeds_change_the_artwork() {
    let backend = GeneratedBackend::default();
    let recipe = Recipe::new(Algorithm::Patchwork, Palette::Fruit);
    let first = backend.generate_with_seed(recipe, 1);
    let second = backend.generate_with_seed(recipe, 2);

    assert_ne!(first.cells, second.cells);
}

#[test]
fn every_generation_has_192_row_major_cells() {
    let backend = GeneratedBackend::default();
    for algorithm in Algorithm::all() {
        let generated = backend.generate(Recipe::new(*algorithm, Palette::Ocean));
        assert_eq!(generated.cells.len(), CELL_COUNT);
    }
}

#[test]
fn every_cell_belongs_to_the_selected_palette() {
    let backend = GeneratedBackend::default();
    for palette in Palette::all() {
        let allowed: HashSet<&str> = palette.emojis().into_iter().collect();
        for algorithm in Algorithm::all() {
            let generated = backend.generate(Recipe::new(*algorithm, *palette));
            assert!(
                generated
                    .cells
                    .iter()
                    .all(|cell| allowed.contains(cell.as_str()))
            );
        }
    }
}

#[test]
fn save_regenerates_and_assigns_a_stable_id() {
    let directory = temporary_directory("save");
    let backend = GeneratedBackend::default();
    backend.activate_data_directory(&directory).unwrap();

    let recipe = Recipe::new(Algorithm::Patchwork, Palette::Fruit);
    let saved = backend.save_recipe(recipe).unwrap();
    let expected = backend.generate_with_seed(recipe, saved.seed);
    let document = backend.read_saved().unwrap();

    assert_eq!(saved.generator_version, GENERATOR_VERSION);
    assert!(!saved.id.is_empty());
    assert_eq!(saved.cells, expected.cells);
    assert_eq!(document.pieces.len(), 1);
    assert_eq!(document.pieces[0].id, saved.id);
    assert_eq!(document.pieces[0].cells, expected.cells);
    assert!(directory.join("emojart.v1.json").is_file());

    remove_directory(&directory);
}

#[test]
fn saved_document_reopens_from_a_real_temporary_directory() {
    let directory = temporary_directory("reopen");
    let recipe = Recipe::new(Algorithm::Ripples, Palette::Ocean);

    let first_backend = GeneratedBackend::default();
    first_backend.activate_data_directory(&directory).unwrap();
    let saved = first_backend.save_recipe(recipe).unwrap();

    let reopened_backend = GeneratedBackend::default();
    reopened_backend
        .activate_data_directory(&directory)
        .unwrap();
    let document = reopened_backend.read_saved().unwrap();

    assert_eq!(document.schema_version, 1);
    assert_eq!(document.generator_version, GENERATOR_VERSION);
    assert_eq!(document.pieces.len(), 1);
    assert_eq!(document.pieces[0].id, saved.id);
    assert_eq!(document.pieces[0].cells, saved.cells);

    remove_directory(&directory);
}

fn temporary_directory(label: &str) -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory =
        std::env::temp_dir().join(format!("emojart-{label}-{}-{nonce}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    directory
}

fn remove_directory(directory: &PathBuf) {
    fs::remove_dir_all(directory).unwrap();
}

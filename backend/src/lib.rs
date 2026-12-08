#![forbid(unsafe_code)]

use std::fs::{self, File, OpenOptions};
use std::future::Future;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use teamarness_package_protocol::JsonValue;
use teamarness_package_sdk::{Backend, BackendError, BackendRequest, Package};

pub const GRID_WIDTH: usize = 16;
pub const GRID_HEIGHT: usize = 12;
pub const CELL_COUNT: usize = GRID_WIDTH * GRID_HEIGHT;
pub const GENERATOR_VERSION: u32 = 1;
const SCHEMA_VERSION: u32 = 1;
const STATE_FILE: &str = "emojart.v1.json";
static FALLBACK_SEED: AtomicU32 = AtomicU32::new(0x6d2b79f5);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Algorithm {
    Waves,
    Ripples,
    Spiral,
    Patchwork,
}

impl Algorithm {
    pub const fn all() -> &'static [Self] {
        &[Self::Waves, Self::Ripples, Self::Spiral, Self::Patchwork]
    }

    pub const fn id(self) -> &'static str {
        match self {
            Self::Waves => "waves",
            Self::Ripples => "ripples",
            Self::Spiral => "spiral",
            Self::Patchwork => "patchwork",
        }
    }

    fn parse(value: &str) -> Result<Self, RecipeError> {
        match value {
            "waves" => Ok(Self::Waves),
            "ripples" => Ok(Self::Ripples),
            "spiral" => Ok(Self::Spiral),
            "patchwork" => Ok(Self::Patchwork),
            _ => Err(RecipeError),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Palette {
    Garden,
    Ocean,
    Moon,
    Fruit,
}

impl Palette {
    pub const fn all() -> &'static [Self] {
        &[Self::Garden, Self::Ocean, Self::Moon, Self::Fruit]
    }

    pub const fn id(self) -> &'static str {
        match self {
            Self::Garden => "garden",
            Self::Ocean => "ocean",
            Self::Moon => "moon",
            Self::Fruit => "fruit",
        }
    }

    pub const fn emojis(self) -> [&'static str; 5] {
        match self {
            Self::Garden => ["🌱", "🌿", "🍀", "🌸", "🌻"],
            Self::Ocean => ["💧", "🐚", "🐠", "🐬", "🌊"],
            Self::Moon => ["🌑", "🌒", "🌓", "🌔", "🌕"],
            Self::Fruit => ["🍓", "🍊", "🍋", "🍏", "🫐"],
        }
    }

    fn parse(value: &str) -> Result<Self, RecipeError> {
        match value {
            "garden" => Ok(Self::Garden),
            "ocean" => Ok(Self::Ocean),
            "moon" => Ok(Self::Moon),
            "fruit" => Ok(Self::Fruit),
            _ => Err(RecipeError),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Recipe {
    pub algorithm: Algorithm,
    pub palette: Palette,
}

impl Recipe {
    pub const fn new(algorithm: Algorithm, palette: Palette) -> Self {
        Self { algorithm, palette }
    }

    pub fn parse(algorithm: &str, palette: &str) -> Result<Self, RecipeError> {
        Ok(Self::new(
            Algorithm::parse(algorithm)?,
            Palette::parse(palette)?,
        ))
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GeneratedPiece {
    pub generator_version: u32,
    pub seed: u32,
    pub algorithm: Algorithm,
    pub palette: Palette,
    pub cells: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SavedPiece {
    pub id: String,
    pub generator_version: u32,
    pub seed: u32,
    pub algorithm: Algorithm,
    pub palette: Palette,
    pub cells: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SavedDocument {
    pub schema_version: u32,
    pub generator_version: u32,
    pub pieces: Vec<SavedPiece>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RecipeError;

impl std::fmt::Display for RecipeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("invalid algorithm or palette")
    }
}

impl std::error::Error for RecipeError {}

#[derive(Default)]
struct BackendState {
    data_directory: Mutex<Option<PathBuf>>,
    last_seed: Mutex<Option<u32>>,
    storage: Mutex<()>,
}

#[derive(Default)]
pub struct GeneratedBackend {
    state: BackendState,
}

impl GeneratedBackend {
    pub async fn serve() -> Result<(), teamarness_package_sdk::SdkError> {
        Package::builder(Arc::new(Self::default())).serve().await
    }

    pub fn generate(&self, recipe: Recipe) -> GeneratedPiece {
        self.generate_with_seed(recipe, self.fresh_seed())
    }

    pub fn generate_with_seed(&self, recipe: Recipe, seed: u32) -> GeneratedPiece {
        GeneratedPiece {
            generator_version: GENERATOR_VERSION,
            seed,
            algorithm: recipe.algorithm,
            palette: recipe.palette,
            cells: generate_cells(recipe, seed),
        }
    }

    pub fn activate_data_directory(&self, directory: &Path) -> Result<(), String> {
        if directory.as_os_str().is_empty() {
            return Err("data directory is empty".into());
        }
        fs::create_dir_all(directory).map_err(|_| "data directory is unavailable".to_owned())?;
        *lock(&self.state.data_directory) = Some(directory.to_path_buf());
        Ok(())
    }

    pub fn read_saved(&self) -> Result<SavedDocument, String> {
        let _storage = lock(&self.state.storage);
        let directory = self.active_directory()?;
        load_document(&directory)
    }

    pub fn save_recipe(&self, recipe: Recipe) -> Result<SavedPiece, String> {
        let _storage = lock(&self.state.storage);
        let directory = self.active_directory()?;
        let mut document = load_document(&directory)?;
        let generated = self.generate(recipe);
        let id = stable_id(generated.seed, &document);
        let saved = SavedPiece {
            id,
            generator_version: generated.generator_version,
            seed: generated.seed,
            algorithm: generated.algorithm,
            palette: generated.palette,
            cells: generated.cells,
        };
        document.pieces.push(saved.clone());
        write_document(&directory, &document)?;
        Ok(saved)
    }

    fn active_directory(&self) -> Result<PathBuf, String> {
        lock(&self.state.data_directory)
            .clone()
            .ok_or_else(|| "lifecycle activation has not supplied a data directory".into())
    }

    fn fresh_seed(&self) -> u32 {
        let mut seed = read_random_seed();
        let mut previous = lock(&self.state.last_seed);
        if previous.is_some_and(|value| value == seed) {
            seed = seed.wrapping_add(1);
        }
        *previous = Some(seed);
        seed
    }

    fn activate_from_request(&self, request: &BackendRequest) -> Result<(), String> {
        let path = request
            .initialization
            .data_directory()
            .as_object()
            .and_then(|value| value.get("path"))
            .and_then(JsonValue::as_str)
            .ok_or_else(|| "lifecycle activation has no data directory".to_owned())?;
        self.activate_data_directory(Path::new(path))
    }

    fn handle_request(&self, request: BackendRequest) -> Result<JsonValue, BackendError> {
        match request.operation.as_str() {
            "lifecycle.activate" | "lifecycle.recover" => {
                self.activate_from_request(&request)
                    .map_err(storage_error)?;
                Ok(empty_object())
            }
            "lifecycle.suspend" | "lifecycle.dispose" => Ok(empty_object()),
            "emojart.read" => self
                .read_saved()
                .map(|document| document_json(&document))
                .map_err(storage_error),
            "emojart.generate" => {
                let recipe = recipe_from_payload(&request.payload)?;
                Ok(generated_json(&self.generate(recipe)))
            }
            "emojart.save" => {
                let recipe = recipe_from_payload(&request.payload)?;
                self.save_recipe(recipe)
                    .map(|piece| saved_piece_json(&piece))
                    .map_err(storage_error)
            }
            _ => Err(BackendError::new(
                "package.unknown_operation",
                false,
                empty_object(),
            )),
        }
    }
}

impl Backend for GeneratedBackend {
    fn handle(
        &self,
        request: BackendRequest,
    ) -> Pin<Box<dyn Future<Output = Result<JsonValue, BackendError>> + Send + '_>> {
        Box::pin(async move { self.handle_request(request) })
    }
}

fn generate_cells(recipe: Recipe, seed: u32) -> Vec<String> {
    let palette = recipe.palette.emojis();
    let mut cells = Vec::with_capacity(CELL_COUNT);
    for y in 0..GRID_HEIGHT {
        for x in 0..GRID_WIDTH {
            let index = match recipe.algorithm {
                Algorithm::Waves => waves_index(seed, x, y),
                Algorithm::Ripples => ripples_index(seed, x, y),
                Algorithm::Spiral => spiral_index(seed, x, y),
                Algorithm::Patchwork => patchwork_index(seed, x, y),
            };
            cells.push(palette[index].to_owned());
        }
    }
    cells
}

fn waves_index(seed: u32, x: usize, y: usize) -> usize {
    let horizontal_frequency = 1.0 + f64::from(seeded_hash(seed, 1) % 3) * 0.35;
    let vertical_frequency = 1.0 + f64::from(seeded_hash(seed, 2) % 3) * 0.35;
    let horizontal_phase = unit_interval(seeded_hash(seed, 3)) * std::f64::consts::TAU;
    let vertical_phase = unit_interval(seeded_hash(seed, 4)) * std::f64::consts::TAU;
    let horizontal =
        normalized(x, GRID_WIDTH) * std::f64::consts::TAU * horizontal_frequency + horizontal_phase;
    let vertical =
        normalized(y, GRID_HEIGHT) * std::f64::consts::TAU * vertical_frequency + vertical_phase;
    value_to_index((horizontal.sin() + vertical.sin()) / 2.0)
}

fn ripples_index(seed: u32, x: usize, y: usize) -> usize {
    let dx = normalized_center(x, GRID_WIDTH);
    let dy = normalized_center(y, GRID_HEIGHT);
    let radius = (dx * dx + dy * dy).sqrt();
    let frequency = 4.0 + f64::from(seeded_hash(seed, 5) % 3) * 0.75;
    let phase = unit_interval(seeded_hash(seed, 6)) * std::f64::consts::TAU;
    value_to_index((radius * std::f64::consts::TAU * frequency + phase).sin())
}

fn spiral_index(seed: u32, x: usize, y: usize) -> usize {
    let dx = normalized_center(x, GRID_WIDTH);
    let dy = normalized_center(y, GRID_HEIGHT);
    let radius = (dx * dx + dy * dy).sqrt();
    let angle = dy.atan2(dx);
    let phase = unit_interval(seeded_hash(seed, 7)) * std::f64::consts::TAU;
    let normalized_radius = (radius / 2.0_f64.sqrt()).min(1.0);
    value_to_index((angle * 3.0 + normalized_radius * std::f64::consts::TAU * 2.5 + phase).sin())
}

fn patchwork_index(seed: u32, x: usize, y: usize) -> usize {
    const ANCHORS: [(usize, usize); 5] = [(2, 2), (13, 2), (8, 6), (3, 10), (13, 9)];
    let mut nearest = 0;
    let mut nearest_distance = f64::INFINITY;
    for (index, (anchor_x, anchor_y)) in ANCHORS.into_iter().enumerate() {
        let jitter_x = (seeded_hash(seed, 10 + index as u32) % 5) as isize - 2;
        let jitter_y = (seeded_hash(seed, 20 + index as u32) % 5) as isize - 2;
        let control_x = (anchor_x as isize + jitter_x).clamp(0, (GRID_WIDTH - 1) as isize);
        let control_y = (anchor_y as isize + jitter_y).clamp(0, (GRID_HEIGHT - 1) as isize);
        let dx = x as isize - control_x;
        let dy = y as isize - control_y;
        let distance = (dx * dx + dy * dy) as f64;
        if distance < nearest_distance {
            nearest = index;
            nearest_distance = distance;
        }
    }
    nearest
}

fn normalized(value: usize, size: usize) -> f64 {
    value as f64 / (size - 1) as f64
}

fn normalized_center(value: usize, size: usize) -> f64 {
    (value as f64 - (size - 1) as f64 / 2.0) / ((size - 1) as f64 / 2.0)
}

fn value_to_index(value: f64) -> usize {
    (((value + 1.0) / 2.0 * 5.0).floor() as usize).min(4)
}

fn unit_interval(value: u32) -> f64 {
    f64::from(value) / f64::from(u32::MAX)
}

fn seeded_hash(seed: u32, salt: u32) -> u32 {
    let mut value = seed.wrapping_add(salt.wrapping_mul(0x9e37_79b9));
    value ^= value >> 16;
    value = value.wrapping_mul(0x7feb_352d);
    value ^= value >> 15;
    value
}

fn recipe_from_payload(payload: &JsonValue) -> Result<Recipe, BackendError> {
    let fields = payload
        .as_object()
        .filter(|fields| {
            fields.len() == 2 && fields.contains_key("algorithm") && fields.contains_key("palette")
        })
        .ok_or_else(invalid_recipe)?;
    let algorithm = fields
        .get("algorithm")
        .and_then(JsonValue::as_str)
        .ok_or_else(invalid_recipe)?;
    let palette = fields
        .get("palette")
        .and_then(JsonValue::as_str)
        .ok_or_else(invalid_recipe)?;
    Recipe::parse(algorithm, palette).map_err(|_| invalid_recipe())
}

fn invalid_recipe() -> BackendError {
    BackendError::new("emojart.invalid_recipe", false, empty_object())
}

fn storage_error(_: String) -> BackendError {
    BackendError::new("emojart.storage_error", false, empty_object())
}

fn stable_id(seed: u32, document: &SavedDocument) -> String {
    let mut id = format!("piece-{seed:08x}");
    let mut suffix = 1;
    while document.pieces.iter().any(|piece| piece.id == id) {
        id = format!("piece-{seed:08x}-{suffix}");
        suffix += 1;
    }
    id
}

fn read_random_seed() -> u32 {
    let mut bytes = [0_u8; 4];
    if File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut bytes))
        .is_ok()
    {
        return u32::from_ne_bytes(bytes);
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.subsec_nanos());
    now ^ FALLBACK_SEED.fetch_add(0x9e3779b9, Ordering::Relaxed)
}

fn write_document(directory: &Path, document: &SavedDocument) -> Result<(), String> {
    let temporary = directory.join(format!(
        "{STATE_FILE}.tmp-{:08x}",
        document.pieces.last().map_or(0, |piece| piece.seed)
    ));
    let bytes = serde_json::to_vec_pretty(&document_json(document))
        .map_err(|_| "state encoding failed".to_owned())?;
    let result = (|| {
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temporary)
            .map_err(|_| "temporary state file could not be created".to_owned())?;
        file.write_all(&bytes)
            .map_err(|_| "state write failed".to_owned())?;
        file.sync_all()
            .map_err(|_| "state sync failed".to_owned())?;
        fs::rename(&temporary, directory.join(STATE_FILE))
            .map_err(|_| "state replacement failed".to_owned())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn load_document(directory: &Path) -> Result<SavedDocument, String> {
    let path = directory.join(STATE_FILE);
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(SavedDocument {
                schema_version: SCHEMA_VERSION,
                generator_version: GENERATOR_VERSION,
                pieces: Vec::new(),
            });
        }
        Err(_) => return Err("state file could not be read".into()),
    };
    let value: JsonValue =
        serde_json::from_slice(&bytes).map_err(|_| "state file is invalid".to_owned())?;
    document_from_json(&value)
}

fn document_from_json(value: &JsonValue) -> Result<SavedDocument, String> {
    let fields = exact_object(value, &["schemaVersion", "generatorVersion", "pieces"])?;
    let schema_version = version_field(fields, "schemaVersion")?;
    let generator_version = version_field(fields, "generatorVersion")?;
    if schema_version != SCHEMA_VERSION || generator_version != GENERATOR_VERSION {
        return Err("state file version is unsupported".into());
    }
    let pieces = fields
        .get("pieces")
        .and_then(JsonValue::as_array)
        .ok_or_else(|| "state pieces are invalid".to_owned())?
        .iter()
        .map(piece_from_json)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(SavedDocument {
        schema_version,
        generator_version,
        pieces,
    })
}

fn piece_from_json(value: &JsonValue) -> Result<SavedPiece, String> {
    let fields = exact_object(
        value,
        &[
            "id",
            "generatorVersion",
            "seed",
            "algorithm",
            "palette",
            "cells",
        ],
    )?;
    let id = fields
        .get("id")
        .and_then(JsonValue::as_str)
        .filter(|id| !id.is_empty())
        .ok_or_else(|| "piece id is invalid".to_owned())?
        .to_owned();
    let generator_version = version_field(fields, "generatorVersion")?;
    if generator_version != GENERATOR_VERSION {
        return Err("piece generator version is unsupported".into());
    }
    let seed = fields
        .get("seed")
        .and_then(JsonValue::as_u64)
        .and_then(|seed| u32::try_from(seed).ok())
        .ok_or_else(|| "piece seed is invalid".to_owned())?;
    let algorithm = Algorithm::parse(
        fields
            .get("algorithm")
            .and_then(JsonValue::as_str)
            .ok_or_else(|| "piece algorithm is invalid".to_owned())?,
    )
    .map_err(|_| "piece algorithm is invalid".to_owned())?;
    let palette = Palette::parse(
        fields
            .get("palette")
            .and_then(JsonValue::as_str)
            .ok_or_else(|| "piece palette is invalid".to_owned())?,
    )
    .map_err(|_| "piece palette is invalid".to_owned())?;
    let cells = cells_from_json(fields.get("cells"), palette)?;
    Ok(SavedPiece {
        id,
        generator_version,
        seed,
        algorithm,
        palette,
        cells,
    })
}

fn cells_from_json(value: Option<&JsonValue>, palette: Palette) -> Result<Vec<String>, String> {
    let allowed = palette.emojis();
    let cells = value
        .and_then(JsonValue::as_array)
        .filter(|cells| cells.len() == CELL_COUNT)
        .ok_or_else(|| "piece cells are invalid".to_owned())?;
    cells
        .iter()
        .map(|cell| {
            let cell = cell
                .as_str()
                .ok_or_else(|| "piece cell is invalid".to_owned())?;
            if allowed.contains(&cell) {
                Ok(cell.to_owned())
            } else {
                Err("piece cell is outside its palette".to_owned())
            }
        })
        .collect()
}

fn exact_object<'a>(
    value: &'a JsonValue,
    names: &[&str],
) -> Result<&'a serde_json::Map<String, JsonValue>, String> {
    let fields = value
        .as_object()
        .ok_or_else(|| "state object is invalid".to_owned())?;
    if fields.len() != names.len() || names.iter().any(|name| !fields.contains_key(*name)) {
        return Err("state object is not closed".into());
    }
    Ok(fields)
}

fn version_field(fields: &serde_json::Map<String, JsonValue>, name: &str) -> Result<u32, String> {
    fields
        .get(name)
        .and_then(JsonValue::as_u64)
        .and_then(|value| u32::try_from(value).ok())
        .ok_or_else(|| format!("{name} is invalid"))
}

fn document_json(document: &SavedDocument) -> JsonValue {
    object([
        ("schemaVersion", JsonValue::from(document.schema_version)),
        (
            "generatorVersion",
            JsonValue::from(document.generator_version),
        ),
        (
            "pieces",
            JsonValue::Array(document.pieces.iter().map(saved_piece_json).collect()),
        ),
    ])
}

fn generated_json(piece: &GeneratedPiece) -> JsonValue {
    object([
        ("generatorVersion", JsonValue::from(piece.generator_version)),
        ("seed", JsonValue::from(piece.seed)),
        ("algorithm", JsonValue::String(piece.algorithm.id().into())),
        ("palette", JsonValue::String(piece.palette.id().into())),
        (
            "cells",
            JsonValue::Array(piece.cells.iter().cloned().map(JsonValue::String).collect()),
        ),
    ])
}

fn saved_piece_json(piece: &SavedPiece) -> JsonValue {
    object([
        ("id", JsonValue::String(piece.id.clone())),
        ("generatorVersion", JsonValue::from(piece.generator_version)),
        ("seed", JsonValue::from(piece.seed)),
        ("algorithm", JsonValue::String(piece.algorithm.id().into())),
        ("palette", JsonValue::String(piece.palette.id().into())),
        (
            "cells",
            JsonValue::Array(piece.cells.iter().cloned().map(JsonValue::String).collect()),
        ),
    ])
}

fn empty_object() -> JsonValue {
    JsonValue::Object(Default::default())
}

fn object<const N: usize>(entries: [(&str, JsonValue); N]) -> JsonValue {
    let mut value = empty_object();
    let fields = value.as_object_mut().expect("new object");
    for (name, entry) in entries {
        fields.insert(name.to_owned(), entry);
    }
    value
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

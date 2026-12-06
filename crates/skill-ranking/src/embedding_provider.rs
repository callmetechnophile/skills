use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

pub const MAX_SEQ_LEN: usize = 256;
pub const MAX_BATCH_SIZE: usize = 64;
pub const DEFAULT_INDEX_BATCH_SIZE: usize = 16;
pub const MAX_INPUT_BYTES: usize = 16 * 1024;
pub const MAX_MODEL_FILE_BYTES: u64 = 512 * 1024 * 1024; // 512 MB upper safety bound
pub const DEFAULT_MODEL_ID: &str = "sentence-transformers/all-MiniLM-L6-v2";
pub const DEFAULT_EMBEDDING_DIMS: usize = 384;

#[derive(Error, Debug)]
pub enum EmbeddingError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Manifest parse error: {0}")]
    Manifest(#[from] serde_json::Error),
    #[error("Model not installed at {0}")]
    ModelNotFound(String),
    #[error("Invalid model metadata: {0}")]
    InvalidMetadata(String),
    #[error("Model checksum mismatch: expected {expected}, actual {actual}")]
    ChecksumMismatch { expected: String, actual: String },
    #[error("Input limit exceeded: {0}")]
    InputLimitExceeded(String),
    #[error("Inference failed: {0}")]
    InferenceFailed(String),
    #[error("Invalid embedding output: {0}")]
    InvalidOutput(String),
    #[error("ONNX feature not enabled in this build")]
    OnnxDisabled,
}

fn default_pooling() -> String {
    "mean_attention_mask".to_string()
}

fn default_true() -> bool {
    true
}

fn default_execution_provider() -> String {
    "CPU".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModelManifest {
    pub model_id: String,
    pub revision: String,
    pub license: String,
    pub sha256: String,
    #[serde(default)]
    pub vocab_sha256: String,
    #[serde(default)]
    pub model_bytes: u64,
    #[serde(default)]
    pub vocab_bytes: u64,
    pub dims: usize,
    pub max_seq_len: usize,
    pub tokenizer_type: String,
    #[serde(default = "default_pooling")]
    pub pooling: String,
    #[serde(default = "default_true")]
    pub normalize_l2: bool,
    #[serde(default = "default_execution_provider")]
    pub execution_provider: String,
    pub model_file: String,
    pub vocab_file: String,
}

impl Default for ModelManifest {
    fn default() -> Self {
        Self {
            model_id: DEFAULT_MODEL_ID.to_string(),
            revision: "main".to_string(),
            license: "Apache-2.0".to_string(),
            sha256: String::new(),
            vocab_sha256: String::new(),
            model_bytes: 0,
            vocab_bytes: 0,
            dims: DEFAULT_EMBEDDING_DIMS,
            max_seq_len: MAX_SEQ_LEN,
            tokenizer_type: "wordpiece".to_string(),
            pooling: default_pooling(),
            normalize_l2: true,
            execution_provider: default_execution_provider(),
            model_file: "model.onnx".to_string(),
            vocab_file: "vocab.txt".to_string(),
        }
    }
}

pub struct ModelManager;

impl ModelManager {
    pub fn default_model_dir(root_dir: &Path) -> PathBuf {
        if let Ok(env_dir) = std::env::var("SKILL_ROUTER_MODEL_DIR") {
            let trimmed = env_dir.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed);
            }
        }
        root_dir
            .join(".skill-router")
            .join("models")
            .join("all-MiniLM-L6-v2")
    }

    pub fn is_immutable_commit_sha(revision: &str) -> bool {
        revision.len() == 40 && revision.chars().all(|c| c.is_ascii_hexdigit())
    }

    pub fn validate_manifest(manifest: &ModelManifest) -> Result<(), EmbeddingError> {
        if manifest.model_id.trim().is_empty() {
            return Err(EmbeddingError::InvalidMetadata(
                "model_id cannot be empty".to_string(),
            ));
        }
        let rev = manifest.revision.trim();
        if rev.is_empty()
            || rev.eq_ignore_ascii_case("local")
            || rev.eq_ignore_ascii_case("unknown")
            || rev.chars().any(|c| c.is_whitespace())
            || rev.contains("..")
            || rev.contains('/')
            || rev.contains('\\')
            || rev.contains('\0')
        {
            return Err(EmbeddingError::InvalidMetadata(format!(
                "Invalid or unpinned revision identifier '{}'",
                manifest.revision
            )));
        }
        if manifest.license.trim().is_empty() {
            return Err(EmbeddingError::InvalidMetadata(
                "license cannot be empty".to_string(),
            ));
        }
        if manifest.dims == 0 || manifest.dims > 4096 {
            return Err(EmbeddingError::InvalidMetadata(format!(
                "dims {} out of supported range 1..=4096",
                manifest.dims
            )));
        }
        if manifest.max_seq_len == 0 || manifest.max_seq_len > MAX_SEQ_LEN {
            return Err(EmbeddingError::InvalidMetadata(format!(
                "max_seq_len {} out of supported range 1..={}",
                manifest.max_seq_len, MAX_SEQ_LEN
            )));
        }
        if manifest.tokenizer_type != "wordpiece" {
            return Err(EmbeddingError::InvalidMetadata(format!(
                "Unsupported tokenizer_type '{}' (expected 'wordpiece')",
                manifest.tokenizer_type
            )));
        }
        if manifest.pooling != "mean_attention_mask" {
            return Err(EmbeddingError::InvalidMetadata(format!(
                "Unsupported pooling '{}' (expected 'mean_attention_mask')",
                manifest.pooling
            )));
        }
        if manifest.sha256.len() != 64 || !manifest.sha256.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(EmbeddingError::InvalidMetadata(
                "sha256 must be a 64-character hex digest".to_string(),
            ));
        }
        if !manifest.vocab_sha256.is_empty()
            && (manifest.vocab_sha256.len() != 64
                || !manifest.vocab_sha256.chars().all(|c| c.is_ascii_hexdigit()))
        {
            return Err(EmbeddingError::InvalidMetadata(
                "vocab_sha256 must be a 64-character hex digest".to_string(),
            ));
        }
        for rel in [&manifest.model_file, &manifest.vocab_file] {
            if rel.is_empty()
                || rel.contains("..")
                || rel.contains('/')
                || rel.contains('\\')
                || rel.contains('\0')
            {
                return Err(EmbeddingError::InvalidMetadata(format!(
                    "Unsafe relative filename '{}' in manifest",
                    rel
                )));
            }
        }
        Ok(())
    }

    pub fn sha256_file(path: &Path) -> Result<String, EmbeddingError> {
        let meta = fs::metadata(path)?;
        if meta.len() > MAX_MODEL_FILE_BYTES {
            return Err(EmbeddingError::InputLimitExceeded(format!(
                "Model file '{}' ({} bytes) exceeds 512MB limit",
                path.display(),
                meta.len()
            )));
        }
        let bytes = fs::read(path)?;
        let mut hasher = Sha256::new();
        hasher.update(&bytes);
        Ok(format!("{:x}", hasher.finalize()))
    }

    pub fn verify_model(model_dir: &Path) -> Result<ModelManifest, EmbeddingError> {
        let manifest_path = model_dir.join("model-manifest.json");
        if !manifest_path.is_file() {
            return Err(EmbeddingError::ModelNotFound(
                manifest_path.display().to_string(),
            ));
        }
        let raw = fs::read_to_string(&manifest_path)?;
        let manifest: ModelManifest = serde_json::from_str(&raw)?;
        Self::validate_manifest(&manifest)?;

        let model_path = model_dir.join(&manifest.model_file);
        if !model_path.is_file() {
            return Err(EmbeddingError::ModelNotFound(
                model_path.display().to_string(),
            ));
        }
        let vocab_path = model_dir.join(&manifest.vocab_file);
        if !vocab_path.is_file() {
            return Err(EmbeddingError::ModelNotFound(
                vocab_path.display().to_string(),
            ));
        }

        // Reject unexpected .onnx files or symlinks inside model_dir
        for entry in fs::read_dir(model_dir)? {
            let entry = entry?;
            let file_type = entry.file_type()?;
            if file_type.is_symlink() {
                return Err(EmbeddingError::InvalidMetadata(format!(
                    "Unexpected symlink '{}' in model directory",
                    entry.path().display()
                )));
            }
            let fname = entry.file_name();
            let fname_str = fname.to_string_lossy();
            if fname_str != "model-manifest.json"
                && fname_str != manifest.model_file
                && fname_str != manifest.vocab_file
                && fname_str.ends_with(".onnx")
            {
                return Err(EmbeddingError::InvalidMetadata(format!(
                    "Unexpected ONNX artifact '{}' in model directory",
                    fname_str
                )));
            }
        }

        let actual_sha = Self::sha256_file(&model_path)?;
        if !actual_sha.eq_ignore_ascii_case(&manifest.sha256) {
            return Err(EmbeddingError::ChecksumMismatch {
                expected: manifest.sha256,
                actual: actual_sha,
            });
        }
        if !manifest.vocab_sha256.is_empty() {
            let actual_vocab_sha = Self::sha256_file(&vocab_path)?;
            if !actual_vocab_sha.eq_ignore_ascii_case(&manifest.vocab_sha256) {
                return Err(EmbeddingError::ChecksumMismatch {
                    expected: manifest.vocab_sha256,
                    actual: actual_vocab_sha,
                });
            }
        }

        let actual_model_bytes = fs::metadata(&model_path)?.len();
        if manifest.model_bytes > 0 && actual_model_bytes != manifest.model_bytes {
            return Err(EmbeddingError::InvalidMetadata(format!(
                "Model size mismatch: expected {} bytes, actual {} bytes",
                manifest.model_bytes, actual_model_bytes
            )));
        }
        let actual_vocab_bytes = fs::metadata(&vocab_path)?.len();
        if manifest.vocab_bytes > 0 && actual_vocab_bytes != manifest.vocab_bytes {
            return Err(EmbeddingError::InvalidMetadata(format!(
                "Vocab size mismatch: expected {} bytes, actual {} bytes",
                manifest.vocab_bytes, actual_vocab_bytes
            )));
        }
        Ok(manifest)
    }

    /// Explicit offline model installation from verified local files using staged atomic renames.
    pub fn install_from_local(
        src_model: &Path,
        src_vocab: &Path,
        manifest: &ModelManifest,
        dest_dir: &Path,
    ) -> Result<ModelManifest, EmbeddingError> {
        let mut enriched = manifest.clone();
        Self::validate_manifest(&enriched)?;
        let actual_sha = Self::sha256_file(src_model)?;
        if !actual_sha.eq_ignore_ascii_case(&enriched.sha256) {
            return Err(EmbeddingError::ChecksumMismatch {
                expected: enriched.sha256.clone(),
                actual: actual_sha,
            });
        }
        let vocab_sha = Self::sha256_file(src_vocab)?;
        if !enriched.vocab_sha256.is_empty()
            && !vocab_sha.eq_ignore_ascii_case(&enriched.vocab_sha256)
        {
            return Err(EmbeddingError::ChecksumMismatch {
                expected: enriched.vocab_sha256.clone(),
                actual: vocab_sha,
            });
        }
        enriched.vocab_sha256 = vocab_sha;
        enriched.model_bytes = fs::metadata(src_model)?.len();
        enriched.vocab_bytes = fs::metadata(src_vocab)?.len();

        fs::create_dir_all(dest_dir)?;
        let tmp_model = dest_dir.join(format!("{}.tmp", enriched.model_file));
        let tmp_vocab = dest_dir.join(format!("{}.tmp", enriched.vocab_file));
        let tmp_manifest = dest_dir.join("model-manifest.json.tmp");

        let copy_res = (|| -> Result<(), EmbeddingError> {
            fs::copy(src_model, &tmp_model)?;
            fs::copy(src_vocab, &tmp_vocab)?;
            let manifest_json = serde_json::to_string_pretty(&enriched)? + "\n";
            fs::write(&tmp_manifest, manifest_json)?;
            fs::rename(&tmp_model, dest_dir.join(&enriched.model_file))?;
            fs::rename(&tmp_vocab, dest_dir.join(&enriched.vocab_file))?;
            fs::rename(&tmp_manifest, dest_dir.join("model-manifest.json"))?;
            Ok(())
        })();

        if let Err(e) = copy_res {
            let _ = fs::remove_file(&tmp_model);
            let _ = fs::remove_file(&tmp_vocab);
            let _ = fs::remove_file(&tmp_manifest);
            return Err(e);
        }
        Ok(enriched)
    }
}

#[derive(Debug, Clone)]
pub struct TokenizedInput {
    pub input_ids: Vec<i64>,
    pub attention_mask: Vec<i64>,
    pub token_type_ids: Vec<i64>,
}

pub struct WordPieceTokenizer {
    vocab: HashMap<String, i64>,
    cls_id: i64,
    sep_id: i64,
    unk_id: i64,
    pad_id: i64,
    max_seq_len: usize,
}

impl WordPieceTokenizer {
    pub fn from_vocab_file(path: &Path, max_seq_len: usize) -> Result<Self, EmbeddingError> {
        let content = fs::read_to_string(path)?;
        Self::from_vocab_str(&content, max_seq_len)
    }

    pub fn from_vocab_str(content: &str, max_seq_len: usize) -> Result<Self, EmbeddingError> {
        if !(4..=MAX_SEQ_LEN).contains(&max_seq_len) {
            return Err(EmbeddingError::InvalidMetadata(format!(
                "max_seq_len {} must be in 4..={}",
                max_seq_len, MAX_SEQ_LEN
            )));
        }
        let mut vocab = HashMap::new();
        for (idx, line) in content.lines().enumerate() {
            let tok = line.trim();
            if !tok.is_empty() {
                vocab.insert(tok.to_string(), idx as i64);
            }
        }
        let cls_id = *vocab.get("[CLS]").unwrap_or(&101);
        let sep_id = *vocab.get("[SEP]").unwrap_or(&102);
        let unk_id = *vocab.get("[UNK]").unwrap_or(&100);
        let pad_id = *vocab.get("[PAD]").unwrap_or(&0);
        Ok(Self {
            vocab,
            cls_id,
            sep_id,
            unk_id,
            pad_id,
            max_seq_len,
        })
    }

    pub fn encode(&self, text: &str) -> Result<TokenizedInput, EmbeddingError> {
        if text.len() > MAX_INPUT_BYTES {
            return Err(EmbeddingError::InputLimitExceeded(format!(
                "Input length {} exceeds {} bytes",
                text.len(),
                MAX_INPUT_BYTES
            )));
        }

        let mut ids = Vec::with_capacity(self.max_seq_len);
        ids.push(self.cls_id);

        let cleaned: String = text
            .to_lowercase()
            .chars()
            .map(|c| {
                let folded = fold_latin_accent(c);
                if folded.is_alphanumeric()
                    || matches!(
                        folded,
                        '\u{0300}'..='\u{036F}' | '\u{0900}'..='\u{0D4D}' | '\u{200C}'..='\u{200D}'
                    )
                {
                    folded
                } else {
                    ' '
                }
            })
            .collect();

        for word in cleaned.split_whitespace() {
            if ids.len() >= self.max_seq_len - 1 {
                break;
            }
            if let Some(&id) = self.vocab.get(word) {
                ids.push(id);
                continue;
            }
            if word.chars().count() > 200 {
                ids.push(self.unk_id);
                continue;
            }
            let chars: Vec<char> = word.chars().collect();
            let mut start = 0;
            let mut subwords = Vec::new();
            let mut is_bad = false;
            while start < chars.len() {
                let mut end = chars.len();
                let mut found = None;
                while start < end {
                    let slice: String = chars[start..end].iter().collect();
                    let cand = if start > 0 {
                        format!("##{}", slice)
                    } else {
                        slice
                    };
                    if let Some(&id) = self.vocab.get(&cand) {
                        found = Some(id);
                        break;
                    }
                    end -= 1;
                }
                if let Some(id) = found {
                    subwords.push(id);
                    start = end;
                } else {
                    is_bad = true;
                    break;
                }
            }
            if is_bad {
                ids.push(self.unk_id);
            } else {
                for sw in subwords {
                    if ids.len() >= self.max_seq_len - 1 {
                        break;
                    }
                    ids.push(sw);
                }
            }
        }

        ids.push(self.sep_id);
        let active_len = ids.len();
        let mut attention_mask = vec![1i64; active_len];
        while ids.len() < self.max_seq_len {
            ids.push(self.pad_id);
            attention_mask.push(0);
        }
        let token_type_ids = vec![0i64; self.max_seq_len];

        Ok(TokenizedInput {
            input_ids: ids,
            attention_mask,
            token_type_ids,
        })
    }
}

pub trait EmbeddingProvider: Send + Sync {
    fn model_id(&self) -> &str;
    fn model_revision(&self) -> &str {
        "unknown"
    }
    fn dimensions(&self) -> usize;
    fn embed_batch(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>, EmbeddingError>;
    fn embed_one(&self, text: &str) -> Result<Vec<f32>, EmbeddingError> {
        let mut batch = self.embed_batch(&[text])?;
        batch
            .pop()
            .ok_or_else(|| EmbeddingError::InvalidOutput("Empty embedding batch".to_string()))
    }
}

pub fn validate_and_normalize_embedding(
    vec: &mut [f32],
    expected_dims: usize,
) -> Result<(), EmbeddingError> {
    if vec.len() != expected_dims {
        return Err(EmbeddingError::InvalidOutput(format!(
            "Expected {} dimensions, got {}",
            expected_dims,
            vec.len()
        )));
    }
    let mut norm_sq = 0.0f32;
    for &v in vec.iter() {
        if !v.is_finite() {
            return Err(EmbeddingError::InvalidOutput(
                "Non-finite (NaN/Inf) embedding component detected".to_string(),
            ));
        }
        norm_sq += v * v;
    }
    let norm = norm_sq.sqrt();
    if norm > 0.0 {
        for v in vec.iter_mut() {
            *v /= norm;
        }
    }
    Ok(())
}

pub fn cosine_similarity_unit(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    if a.iter().any(|x| !x.is_finite()) || b.iter().any(|y| !y.is_finite()) {
        return 0.0;
    }
    let dot: f32 = a.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
    if !dot.is_finite() {
        return 0.0;
    }
    dot.clamp(-1.0, 1.0)
}

fn fold_latin_accent(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'ç' => 'c',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ñ' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        'ý' | 'ÿ' => 'y',
        _ => c,
    }
}

#[cfg(feature = "onnx")]
static ORT_ENV: std::sync::OnceLock<ort::environment::Environment> = std::sync::OnceLock::new();

#[cfg(feature = "onnx")]
pub struct OnnxEmbeddingProvider {
    manifest: ModelManifest,
    tokenizer: WordPieceTokenizer,
    session: std::sync::Mutex<ort::session::Session>,
}

#[cfg(feature = "onnx")]
impl OnnxEmbeddingProvider {
    pub fn load(model_dir: &Path) -> Result<Self, EmbeddingError> {
        let manifest = ModelManager::verify_model(model_dir)?;
        let tokenizer = WordPieceTokenizer::from_vocab_file(
            &model_dir.join(&manifest.vocab_file),
            manifest.max_seq_len,
        )?;
        let model_path = model_dir.join(&manifest.model_file);
        if let Some(dylib_path) = std::env::var_os("ORT_DYLIB_PATH") {
            let p = PathBuf::from(&dylib_path);
            if !p.is_file() {
                return Err(EmbeddingError::InferenceFailed(format!(
                    "ORT_DYLIB_PATH does not point to an existing file: {}",
                    p.display()
                )));
            }
        }
        let env = if let Some(existing) = ORT_ENV.get() {
            existing
        } else {
            let init_res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                ort::init()
                    .with_name("skill-router")
                    .build()
                    .map_err(|e| EmbeddingError::InferenceFailed(e.to_string()))
            }));
            let built = match init_res {
                Ok(res) => res?,
                Err(_) => {
                    return Err(EmbeddingError::InferenceFailed(
                        "ONNX Runtime shared library could not be loaded".to_string(),
                    ));
                }
            };
            let _ = ORT_ENV.set(built);
            ORT_ENV.get().ok_or_else(|| {
                EmbeddingError::InferenceFailed("Failed to cache ONNX Environment".to_string())
            })?
        };
        let session = ort::session::Session::builder(env)
            .map_err(|e| EmbeddingError::InferenceFailed(e.to_string()))?
            .with_intra_threads(1)
            .map_err(|e| EmbeddingError::InferenceFailed(e.to_string()))?
            .commit_from_file(&model_path)
            .map_err(|e| EmbeddingError::InferenceFailed(e.to_string()))?;
        Ok(Self {
            manifest,
            tokenizer,
            session: std::sync::Mutex::new(session),
        })
    }
}

#[cfg(feature = "onnx")]
impl EmbeddingProvider for OnnxEmbeddingProvider {
    fn model_id(&self) -> &str {
        &self.manifest.model_id
    }

    fn model_revision(&self) -> &str {
        &self.manifest.revision
    }

    fn dimensions(&self) -> usize {
        self.manifest.dims
    }

    fn embed_batch(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>, EmbeddingError> {
        if texts.is_empty() {
            return Ok(vec![]);
        }
        if texts.len() > MAX_BATCH_SIZE {
            return Err(EmbeddingError::InputLimitExceeded(format!(
                "Batch size {} exceeds MAX_BATCH_SIZE {}",
                texts.len(),
                MAX_BATCH_SIZE
            )));
        }

        let batch_len = texts.len();
        let mut encoded = Vec::with_capacity(batch_len);
        let mut max_active_len = 1usize;
        for t in texts {
            let enc = self.tokenizer.encode(t)?;
            let active = enc
                .attention_mask
                .iter()
                .take_while(|&&m| m != 0)
                .count()
                .max(1);
            if active > max_active_len {
                max_active_len = active;
            }
            encoded.push(enc);
        }
        let seq_len = max_active_len.min(self.manifest.max_seq_len);
        let mut input_ids = Vec::with_capacity(batch_len * seq_len);
        let mut attention_mask = Vec::with_capacity(batch_len * seq_len);
        let mut token_type_ids = Vec::with_capacity(batch_len * seq_len);
        for enc in &encoded {
            input_ids.extend_from_slice(&enc.input_ids[..seq_len]);
            attention_mask.extend_from_slice(&enc.attention_mask[..seq_len]);
            token_type_ids.extend_from_slice(&enc.token_type_ids[..seq_len]);
        }

        let mut session = self.session.lock().map_err(|_| {
            EmbeddingError::InferenceFailed("ONNX session mutex poisoned".to_string())
        })?;

        let shape = [batch_len, seq_len];
        let outputs = session
            .run(ort::inputs![
                "input_ids" => ort::value::TensorRef::from_array_view((shape, input_ids.as_slice()))
                    .map_err(|e| EmbeddingError::InferenceFailed(e.to_string()))?,
                "attention_mask" => ort::value::TensorRef::from_array_view((shape, attention_mask.as_slice()))
                    .map_err(|e| EmbeddingError::InferenceFailed(e.to_string()))?,
                "token_type_ids" => ort::value::TensorRef::from_array_view((shape, token_type_ids.as_slice()))
                    .map_err(|e| EmbeddingError::InferenceFailed(e.to_string()))?,
            ])
            .map_err(|e| EmbeddingError::InferenceFailed(e.to_string()))?;

        let (shape, data) = outputs[0]
            .try_extract_tensor::<f32>()
            .map_err(|e| EmbeddingError::InvalidOutput(e.to_string()))?;

        let dims = self.manifest.dims;
        let shape_dims: Vec<usize> = shape.iter().map(|&d| d.max(0) as usize).collect();
        let mut out = Vec::with_capacity(batch_len);
        if shape_dims == [batch_len, seq_len, dims] {
            for b in 0..batch_len {
                let mut pooled = vec![0.0f32; dims];
                let mut mask_sum = 0.0f32;
                for s in 0..seq_len {
                    let m = attention_mask[b * seq_len + s] as f32;
                    if m > 0.0 {
                        mask_sum += m;
                        let base = (b * seq_len + s) * dims;
                        for d in 0..dims {
                            pooled[d] += data[base + d] * m;
                        }
                    }
                }
                if mask_sum > 0.0 {
                    for v in &mut pooled {
                        *v /= mask_sum;
                    }
                }
                validate_and_normalize_embedding(&mut pooled, dims)?;
                out.push(pooled);
            }
        } else if shape_dims == [batch_len, dims] {
            for b in 0..batch_len {
                let start = b * dims;
                let mut pooled = data[start..start + dims].to_vec();
                validate_and_normalize_embedding(&mut pooled, dims)?;
                out.push(pooled);
            }
        } else {
            return Err(EmbeddingError::InvalidOutput(format!(
                "Unexpected ONNX output tensor shape {:?}; expected [{}, {}, {}] or [{}, {}]",
                shape_dims, batch_len, seq_len, dims, batch_len, dims
            )));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_model_manifest_checksum_and_install_verification() {
        let temp_dir = std::env::temp_dir().join(format!("onnx_m2_{}", uuid_like()));
        let src_dir = temp_dir.join("src");
        let dest_dir = temp_dir.join("dest");
        fs::create_dir_all(&src_dir).unwrap();

        let model_bytes = b"dummy-onnx-model-bytes-for-checksum-test";
        let src_model = src_dir.join("model.onnx");
        let src_vocab = src_dir.join("vocab.txt");
        fs::write(&src_model, model_bytes).unwrap();
        fs::write(&src_vocab, "[PAD]\n[UNK]\n[CLS]\n[SEP]\nrust\ntokio\n").unwrap();

        let sha = ModelManager::sha256_file(&src_model).unwrap();
        let manifest = ModelManifest {
            sha256: sha.clone(),
            ..Default::default()
        };

        ModelManager::install_from_local(&src_model, &src_vocab, &manifest, &dest_dir).unwrap();
        let verified = ModelManager::verify_model(&dest_dir).unwrap();
        assert_eq!(verified.sha256, sha);

        // Tamper model -> ChecksumMismatch
        fs::write(dest_dir.join("model.onnx"), b"tampered-model").unwrap();
        assert!(matches!(
            ModelManager::verify_model(&dest_dir),
            Err(EmbeddingError::ChecksumMismatch { .. })
        ));

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_wordpiece_tokenizer_and_embedding_validation() {
        let tok = WordPieceTokenizer::from_vocab_str(
            "[PAD]\n[UNK]\n[CLS]\n[SEP]\npostgres\nquery\n##ing\n",
            16,
        )
        .unwrap();
        let enc = tok.encode("Postgres querying unknown").unwrap();
        assert_eq!(enc.input_ids.len(), 16);
        assert_eq!(enc.attention_mask.iter().sum::<i64>(), 6); // [CLS], postgres, query, ##ing, [UNK], [SEP]

        let long_str = "a".repeat(MAX_INPUT_BYTES + 1);
        assert!(matches!(
            tok.encode(&long_str),
            Err(EmbeddingError::InputLimitExceeded(_))
        ));

        let long_unbroken_word = "x".repeat(5000);
        let enc_long_word = tok.encode(&long_unbroken_word).unwrap();
        assert_eq!(enc_long_word.input_ids[1], tok.unk_id);

        let mut bad = vec![0.5f32, f32::NAN, 0.1];
        assert!(matches!(
            validate_and_normalize_embedding(&mut bad, 3),
            Err(EmbeddingError::InvalidOutput(_))
        ));

        let mut good = vec![3.0f32, 4.0f32];
        validate_and_normalize_embedding(&mut good, 2).unwrap();
        assert!((good[0] - 0.6).abs() < 1e-5);
        assert!((good[1] - 0.8).abs() < 1e-5);
    }

    #[test]
    fn test_model_manifest_rejects_unsafe_metadata() {
        let mut m = ModelManifest {
            sha256: "a".repeat(64),
            ..Default::default()
        };
        assert!(ModelManager::validate_manifest(&m).is_ok());

        m.dims = 0;
        assert!(matches!(
            ModelManager::validate_manifest(&m),
            Err(EmbeddingError::InvalidMetadata(_))
        ));
        m.dims = 384;

        m.max_seq_len = MAX_SEQ_LEN + 1;
        assert!(matches!(
            ModelManager::validate_manifest(&m),
            Err(EmbeddingError::InvalidMetadata(_))
        ));
        m.max_seq_len = MAX_SEQ_LEN;

        m.model_file = "../evil.onnx".to_string();
        assert!(matches!(
            ModelManager::validate_manifest(&m),
            Err(EmbeddingError::InvalidMetadata(_))
        ));
        m.model_file = "model.onnx".to_string();

        m.sha256 = "not-hex".to_string();
        assert!(matches!(
            ModelManager::validate_manifest(&m),
            Err(EmbeddingError::InvalidMetadata(_))
        ));
    }

    #[test]
    fn test_missing_model_and_vocab_files_rejected() {
        let temp_dir = std::env::temp_dir().join(format!("onnx_missing_{}", uuid_like()));
        fs::create_dir_all(&temp_dir).unwrap();

        // Missing manifest -> ModelNotFound
        assert!(matches!(
            ModelManager::verify_model(&temp_dir),
            Err(EmbeddingError::ModelNotFound(_))
        ));

        // Manifest present, missing model.onnx -> ModelNotFound
        let manifest = ModelManifest {
            sha256: "a".repeat(64),
            ..Default::default()
        };
        fs::write(
            temp_dir.join("model-manifest.json"),
            serde_json::to_string(&manifest).unwrap(),
        )
        .unwrap();
        assert!(matches!(
            ModelManager::verify_model(&temp_dir),
            Err(EmbeddingError::ModelNotFound(_))
        ));

        // model.onnx present with matching sha256, missing vocab.txt -> ModelNotFound
        let model_path = temp_dir.join("model.onnx");
        fs::write(&model_path, b"dummy").unwrap();
        let sha = ModelManager::sha256_file(&model_path).unwrap();
        let manifest_with_sha = ModelManifest {
            sha256: sha,
            ..Default::default()
        };
        fs::write(
            temp_dir.join("model-manifest.json"),
            serde_json::to_string(&manifest_with_sha).unwrap(),
        )
        .unwrap();
        assert!(matches!(
            ModelManager::verify_model(&temp_dir),
            Err(EmbeddingError::ModelNotFound(_))
        ));

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_embedding_validation_rejects_wrong_dims_and_inf() {
        let mut wrong_dims = vec![1.0f32, 0.0];
        assert!(matches!(
            validate_and_normalize_embedding(&mut wrong_dims, 3),
            Err(EmbeddingError::InvalidOutput(_))
        ));

        let mut has_inf = vec![f32::INFINITY, 1.0];
        assert!(matches!(
            validate_and_normalize_embedding(&mut has_inf, 2),
            Err(EmbeddingError::InvalidOutput(_))
        ));

        let mut zero_norm = vec![0.0f32, 0.0];
        assert!(validate_and_normalize_embedding(&mut zero_norm, 2).is_ok());
        assert_eq!(zero_norm, vec![0.0, 0.0]);
    }

    #[test]
    fn test_provenance_revision_vocab_size_and_unexpected_files() {
        // 1. Invalid / unpinned revision identifiers rejected
        for bad_rev in ["", "local", "unknown", "bad rev", "../evil", "a/b"] {
            let m = ModelManifest {
                revision: bad_rev.to_string(),
                sha256: "a".repeat(64),
                ..Default::default()
            };
            assert!(
                matches!(
                    ModelManager::validate_manifest(&m),
                    Err(EmbeddingError::InvalidMetadata(_))
                ),
                "expected invalid revision '{}' to fail",
                bad_rev
            );
        }

        // 2. Immutable 40-char commit SHA accepted
        let commit_sha = "1110a243fdf4706b3f48f1d95db1a4f5529b4d41";
        assert!(ModelManager::is_immutable_commit_sha(commit_sha));
        assert!(!ModelManager::is_immutable_commit_sha("main"));

        // 3. Invalid tokenizer_type / pooling / missing license rejected
        let mut m_tok = ModelManifest {
            revision: commit_sha.to_string(),
            sha256: "a".repeat(64),
            tokenizer_type: "bpe".to_string(),
            ..Default::default()
        };
        assert!(matches!(
            ModelManager::validate_manifest(&m_tok),
            Err(EmbeddingError::InvalidMetadata(_))
        ));
        m_tok.tokenizer_type = "wordpiece".to_string();
        m_tok.pooling = "cls".to_string();
        assert!(matches!(
            ModelManager::validate_manifest(&m_tok),
            Err(EmbeddingError::InvalidMetadata(_))
        ));
        m_tok.pooling = "mean_attention_mask".to_string();
        m_tok.license = " ".to_string();
        assert!(matches!(
            ModelManager::validate_manifest(&m_tok),
            Err(EmbeddingError::InvalidMetadata(_))
        ));

        // 4. Vocab checksum, size mismatch, and unexpected .onnx artifact detection
        let temp_dir = std::env::temp_dir().join(format!("onnx_prov_{}", uuid_like()));
        let src_dir = temp_dir.join("src");
        let dest_dir = temp_dir.join("dest");
        fs::create_dir_all(&src_dir).unwrap();

        let src_model = src_dir.join("model.onnx");
        let src_vocab = src_dir.join("vocab.txt");
        fs::write(&src_model, b"onnx-bytes-123").unwrap();
        fs::write(&src_vocab, "[PAD]\n[UNK]\n[CLS]\n[SEP]\nrust\n").unwrap();

        let manifest = ModelManifest {
            revision: commit_sha.to_string(),
            sha256: ModelManager::sha256_file(&src_model).unwrap(),
            ..Default::default()
        };
        let installed =
            ModelManager::install_from_local(&src_model, &src_vocab, &manifest, &dest_dir).unwrap();
        assert_eq!(installed.model_bytes, 14);
        assert!(!installed.vocab_sha256.is_empty());
        assert!(ModelManager::verify_model(&dest_dir).is_ok());

        // Unexpected .onnx file in model_dir -> rejected
        fs::write(dest_dir.join("rogue.onnx"), b"rogue").unwrap();
        assert!(matches!(
            ModelManager::verify_model(&dest_dir),
            Err(EmbeddingError::InvalidMetadata(_))
        ));
        let _ = fs::remove_file(dest_dir.join("rogue.onnx"));

        // Tamper vocab.txt with same length? No, different content -> size or checksum mismatch
        fs::write(
            dest_dir.join("vocab.txt"),
            "[PAD]\n[UNK]\n[CLS]\n[SEP]\nhack\n",
        )
        .unwrap();
        assert!(matches!(
            ModelManager::verify_model(&dest_dir),
            Err(EmbeddingError::ChecksumMismatch { .. })
        ));

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[cfg(feature = "onnx")]
    #[test]
    #[ignore = "requires onnxruntime shared library (ORT_DYLIB_PATH)"]
    fn test_invalid_onnx_bytes_rejected_cleanly() {
        let temp_dir = std::env::temp_dir().join(format!("onnx_corrupt_{}", uuid_like()));
        let src_dir = temp_dir.join("src");
        let dest_dir = temp_dir.join("dest");
        fs::create_dir_all(&src_dir).unwrap();

        let src_model = src_dir.join("model.onnx");
        let src_vocab = src_dir.join("vocab.txt");
        fs::write(&src_model, b"not-a-valid-onnx-protobuf").unwrap();
        fs::write(&src_vocab, "[PAD]\n[UNK]\n[CLS]\n[SEP]\nrust\n").unwrap();

        let manifest = ModelManifest {
            sha256: ModelManager::sha256_file(&src_model).unwrap(),
            ..Default::default()
        };
        ModelManager::install_from_local(&src_model, &src_vocab, &manifest, &dest_dir).unwrap();
        let res = OnnxEmbeddingProvider::load(&dest_dir);
        assert!(matches!(res, Err(EmbeddingError::InferenceFailed(_))));

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[cfg(feature = "onnx")]
    #[test]
    #[ignore = "requires onnxruntime shared library (ORT_DYLIB_PATH) and local all-MiniLM-L6-v2 model"]
    fn test_dynamic_seq_len_batch_matches_single_embedding() {
        let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(|p| p.parent())
            .expect("workspace root");
        let model_dir = ModelManager::default_model_dir(repo_root);
        if !model_dir.exists() {
            panic!("local model directory not found at {}", model_dir.display());
        }
        let provider = OnnxEmbeddingProvider::load(&model_dir).expect("load local ONNX model");

        let short = "rust async tokio";
        let medium = "postgresql query optimization indexing btree vacuum execution plan and relational schema design";
        let single_short = provider.embed_one(short).expect("embed_one short");
        let single_medium = provider.embed_one(medium).expect("embed_one medium");
        let batched = provider
            .embed_batch(&[short, medium])
            .expect("embed_batch [short, medium]");
        assert_eq!(batched.len(), 2);
        assert_eq!(batched[0].len(), single_short.len());
        assert_eq!(batched[1].len(), single_medium.len());

        let max_diff_short = batched[0]
            .iter()
            .zip(single_short.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        let max_diff_medium = batched[1]
            .iter()
            .zip(single_medium.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);

        assert!(
            max_diff_short < 1e-5,
            "short text batch vs single max diff {max_diff_short} >= 1e-5"
        );
        assert!(
            max_diff_medium < 1e-5,
            "medium text batch vs single max diff {max_diff_medium} >= 1e-5"
        );
    }

    #[test]
    fn test_wordpiece_unicode_and_cosine_non_finite() {
        let tok =
            WordPieceTokenizer::from_vocab_str("[PAD]\n[UNK]\n[CLS]\n[SEP]\ncafe\n", 16).unwrap();

        let ids_latin = tok.encode("Café").unwrap().input_ids;
        assert_eq!(&ids_latin[..3], &[2, 4, 3]);

        let ids_cjk = tok.encode("日本語").unwrap().input_ids;
        assert_eq!(&ids_cjk[..3], &[2, 1, 3]);

        assert_eq!(cosine_similarity_unit(&[f32::NAN, 1.0], &[1.0, 0.0]), 0.0);
        assert_eq!(
            cosine_similarity_unit(&[f32::INFINITY, 0.0], &[1.0, 0.0]),
            0.0
        );
    }

    fn uuid_like() -> u128 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    }
}

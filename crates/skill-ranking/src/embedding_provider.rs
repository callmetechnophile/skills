use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

pub const MAX_SEQ_LEN: usize = 256;
pub const MAX_BATCH_SIZE: usize = 64;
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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModelManifest {
    pub model_id: String,
    pub revision: String,
    pub license: String,
    pub sha256: String,
    pub dims: usize,
    pub max_seq_len: usize,
    pub tokenizer_type: String,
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
            dims: DEFAULT_EMBEDDING_DIMS,
            max_seq_len: MAX_SEQ_LEN,
            tokenizer_type: "wordpiece".to_string(),
            model_file: "model.onnx".to_string(),
            vocab_file: "vocab.txt".to_string(),
        }
    }
}

pub struct ModelManager;

impl ModelManager {
    pub fn default_model_dir(root_dir: &Path) -> PathBuf {
        root_dir
            .join(".skill-router")
            .join("models")
            .join("all-MiniLM-L6-v2")
    }

    pub fn validate_manifest(manifest: &ModelManifest) -> Result<(), EmbeddingError> {
        if manifest.model_id.trim().is_empty() {
            return Err(EmbeddingError::InvalidMetadata(
                "model_id cannot be empty".to_string(),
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
        if manifest.sha256.len() != 64 || !manifest.sha256.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(EmbeddingError::InvalidMetadata(
                "sha256 must be a 64-character hex digest".to_string(),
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

        let actual_sha = Self::sha256_file(&model_path)?;
        if !actual_sha.eq_ignore_ascii_case(&manifest.sha256) {
            return Err(EmbeddingError::ChecksumMismatch {
                expected: manifest.sha256,
                actual: actual_sha,
            });
        }
        Ok(manifest)
    }

    /// Explicit offline model installation from verified local files.
    pub fn install_from_local(
        src_model: &Path,
        src_vocab: &Path,
        manifest: &ModelManifest,
        dest_dir: &Path,
    ) -> Result<ModelManifest, EmbeddingError> {
        Self::validate_manifest(manifest)?;
        let actual_sha = Self::sha256_file(src_model)?;
        if !actual_sha.eq_ignore_ascii_case(&manifest.sha256) {
            return Err(EmbeddingError::ChecksumMismatch {
                expected: manifest.sha256.clone(),
                actual: actual_sha,
            });
        }
        fs::create_dir_all(dest_dir)?;
        fs::copy(src_model, dest_dir.join(&manifest.model_file))?;
        fs::copy(src_vocab, dest_dir.join(&manifest.vocab_file))?;
        let manifest_json = serde_json::to_string_pretty(manifest)? + "\n";
        fs::write(dest_dir.join("model-manifest.json"), manifest_json)?;
        Ok(manifest.clone())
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
            .map(|c| if c.is_ascii_alphanumeric() { c } else { ' ' })
            .collect();

        for word in cleaned.split_whitespace() {
            if ids.len() >= self.max_seq_len - 1 {
                break;
            }
            if let Some(&id) = self.vocab.get(word) {
                ids.push(id);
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
    a.iter()
        .zip(b.iter())
        .map(|(x, y)| x * y)
        .sum::<f32>()
        .clamp(-1.0, 1.0)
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
        let env = if let Some(existing) = ORT_ENV.get() {
            existing
        } else {
            let built = ort::init()
                .with_name("skill-router")
                .build()
                .map_err(|e| EmbeddingError::InferenceFailed(e.to_string()))?;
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
        let seq_len = self.manifest.max_seq_len;
        let mut input_ids = Vec::with_capacity(batch_len * seq_len);
        let mut attention_mask = Vec::with_capacity(batch_len * seq_len);
        let mut token_type_ids = Vec::with_capacity(batch_len * seq_len);
        for t in texts {
            let enc = self.tokenizer.encode(t)?;
            input_ids.extend_from_slice(&enc.input_ids);
            attention_mask.extend_from_slice(&enc.attention_mask);
            token_type_ids.extend_from_slice(&enc.token_type_ids);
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
            temp_dir.join("manifest.json"),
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
            temp_dir.join("manifest.json"),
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

    fn uuid_like() -> u128 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    }
}

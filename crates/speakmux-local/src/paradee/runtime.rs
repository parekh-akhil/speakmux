//! Running an ONNX file with the ONNX Runtime that is inside the speech
//! library. `.cargo/config.toml` says how the two are put together.

use std::path::Path;
use std::sync::{Mutex, PoisonError};

use ort::environment::Environment;
use ort::ep::CPU;
use ort::session::{Session, SessionInputs};
use ort::value::Tensor;

use crate::engine::EngineError;

/// One open file. The runtime needs it for itself while it runs.
pub(super) struct Graph(Mutex<Session>);

/// What the runtime is told once, for all files.
pub(super) fn environment() -> Result<Environment, EngineError> {
    let set = ort::init().with_name("speakmux").with_telemetry(false);
    set.build().map_err(|_| EngineError::NotOpened)
}

impl Graph {
    /// Opens the file at `path`, to run on `threads` threads.
    pub(super) fn open(
        environment: &Environment,
        path: &Path,
        threads: u16,
    ) -> Result<Self, EngineError> {
        if !path.is_file() {
            return Err(EngineError::FileMissing(path.to_owned()));
        }
        let open = || {
            Session::builder(environment)?
                .with_intra_threads(usize::from(threads.max(1)))?
                .with_inter_threads(1)?
                // Else the memory of the longest sentence is kept for good.
                .with_memory_pattern(false)?
                .with_execution_providers([CPU::default().with_arena_allocator(false).build()])?
                .commit_from_file(path)
        };
        let session = open().map_err(|_| EngineError::NotOpened)?;
        Ok(Self(Mutex::new(session)))
    }

    /// Runs the file with `inputs` and gives what `read` makes of the output
    /// called `output`.
    pub(super) fn run<T: ort::value::PrimitiveTensorElementType + Clone>(
        &self,
        inputs: impl FnOnce() -> ort::Result<SessionInputs<'static, 'static>>,
        output: &str,
    ) -> Result<Vec<T>, EngineError> {
        let mut session = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let given = (|| {
            let made = session.run(inputs()?)?;
            let made = made.get(output).map(|value| {
                let (_, numbers) = value.try_extract_tensor::<T>()?;
                Ok::<_, ort::Error>(numbers.to_vec())
            });
            made.transpose()
        })();
        given.ok().flatten().ok_or(EngineError::NoResult)
    }
}

/// `numbers` as an input of `shape`.
pub(super) fn tensor<T>(shape: [usize; 2], numbers: Vec<T>) -> ort::Result<Tensor<T>>
where
    T: ort::value::PrimitiveTensorElementType + std::fmt::Debug + Clone + 'static,
{
    Tensor::from_array((shape, numbers))
}

use std::{fs::OpenOptions, thread};

use crate::{
    error::DdsError,
    utils::{
        compare_blocks, finish_progress, open_output, progress_bar, validate_paths, worker_result,
    },
    Dds, BLOCK_SIZE,
};

pub fn controller(cfg: Dds) -> Result<(), DdsError> {
    validate_paths(&cfg)?;
    let pb = progress_bar()?;
    let worker_pb = pb.clone();
    let result = thread::Builder::new()
        .name("controller".to_string())
        .stack_size(BLOCK_SIZE + 1024 * 1024)
        .spawn(move || {
            let output = open_output(&cfg.output, OpenOptions::new().read(true).write(true))?;
            compare_blocks(&cfg, output, &worker_pb, |job, file| {
                job.write_output(file, &cfg.output)?;
                Ok(())
            })
        })
        .map_err(|source| DdsError::ThreadSpawn {
            worker: "controller",
            source,
        })
        .and_then(|handle| worker_result("controller", handle.join()));

    finish_progress(&pb, &result);
    result
}

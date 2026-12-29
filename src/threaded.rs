use std::{
    fs::OpenOptions,
    sync::mpsc::{self, Receiver, SyncSender},
    thread,
    time::Instant,
};

use indicatif::{MultiProgress, ProgressBar};

use crate::{
    error::DdsError,
    utils::{
        compare_blocks, finish_progress, open_output, progress_bar, validate_paths, worker_result,
        WriteJob,
    },
    Dds, BLOCK_SIZE,
};

fn reader(cfg: &Dds, write_q: SyncSender<WriteJob>, pb: &ProgressBar) -> Result<(), DdsError> {
    let output = open_output(&cfg.output, OpenOptions::new().read(true))?;
    compare_blocks(cfg, output, pb, |job, _| {
        write_q.send(job).map_err(|_| DdsError::ChannelClosed)
    })
}

fn writer(cfg: &Dds, write_q: Receiver<WriteJob>, pb: &MultiProgress) -> Result<(), DdsError> {
    let mut output = open_output(&cfg.output, OpenOptions::new().write(true))?;
    let mut average = 0;
    let mut samples = 0;

    // The reader drops the only sender when it finishes. Drain any queued jobs.
    let mut start = Instant::now();
    for job in write_q {
        samples += 1;

        average -= average / samples;
        average += (Instant::now() - start).as_nanos() as u64 / samples;

        let offset = job.offset;
        let written = job.write_output(&mut output, &cfg.output)?;
        pb.println(format!("Wrote {written} bytes at offset [{offset}]"))
            .map_err(DdsError::TerminalOutput)?;

        start = Instant::now();
    }
    Ok(())
}

pub fn controller(cfg: Dds) -> Result<(), DdsError> {
    validate_paths(&cfg)?;

    let m_pb = MultiProgress::new();
    let pb = m_pb.add(progress_bar()?);
    let result = thread::scope(|scope| {
        let (write_q_tx, write_q_rx) = mpsc::sync_channel(100);

        // Start the writer first. A failed reader spawn drops the sender,
        // letting the writer finish even when there is no reader to join.
        let writer_thread = thread::Builder::new()
            .name("writer".to_string())
            .spawn_scoped(scope, || writer(&cfg, write_q_rx, &m_pb))
            .map_err(|source| DdsError::ThreadSpawn {
                worker: "writer",
                source,
            })?;
        let reader_thread = thread::Builder::new()
            .stack_size(BLOCK_SIZE + 1024 * 1024)
            .name("reader".to_string())
            .spawn_scoped(scope, || reader(&cfg, write_q_tx, &pb))
            .map_err(|source| DdsError::ThreadSpawn {
                worker: "reader",
                source,
            });

        // Join both before propagating errors. A writer failure can also
        // cause the reader's send to fail, so prefer the writer's cause.
        let reader_result = reader_thread.and_then(|handle| worker_result("reader", handle.join()));
        let writer_result = worker_result("writer", writer_thread.join());
        writer_result.and(reader_result)
    });

    finish_progress(&pb, &result);
    result
}

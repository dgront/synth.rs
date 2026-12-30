use std::io;
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::Arc;
use std::thread;

use axum::routing::{get, post};
use axum::{Router};
use clap::{Parser, ValueEnum};
use synth::modules::RtMessage;
use synth::playback_state::PlaybackState;
use synth::Synthesizer;
use tokio::net::TcpListener;

// --- Code related to the Quad instrument interface is in a separate module ---
#[path = "web/quad.rs"]
mod quad;
use crate::quad::{quad_activity, quad_control, quad_index_html, quad_load_preset, quad_script, quad_stylesheet, QuadState};

/// List of supported instruments.
///
/// Each variant corresponds to a specific synthesizer interface that can be served by this application.
#[derive(Clone, Copy, ValueEnum)]
enum Instrument {
    Quad,
}

#[derive(Parser)]
#[command(about = "Serve a synthesizer interface")]
struct Args {
    /// Instrument interface to serve.
    #[arg(long, value_enum, default_value = "quad")]
    instrument: Instrument,

    /// HTTP port to listen on.
    #[arg(long, default_value_t = 8080)]
    port: u16,

    /// IPv4 address to listen on. The default accepts connections on all interfaces.
    #[arg(long, default_value_t = Ipv4Addr::UNSPECIFIED)]
    bind: Ipv4Addr,

    /// Directory containing QUAD TOML presets.
    #[arg(long, default_value = "instruments/quad")]
    patch_dir: PathBuf,
}

struct AudioPlayback {
    sender: SyncSender<RtMessage>,
    activity: Arc<PlaybackState>,
    stop: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    thread: thread::JoinHandle<()>,
}

impl AudioPlayback {
    fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Relaxed);
    }

    fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }

    fn is_playing(&self) -> bool {
        !self.is_paused() && !self.stop.load(Ordering::Relaxed) && !self.thread.is_finished()
    }

    fn stop(self) -> io::Result<()> {
        self.stop.store(true, Ordering::Relaxed);
        self.thread.join().map_err(|_| io::Error::other("Audio thread panicked"))
    }
}

fn start_audio(patch: String) -> io::Result<AudioPlayback> {
    let (ready, startup) = sync_channel(1);
    let stop = Arc::new(AtomicBool::new(false));
    let paused = Arc::new(AtomicBool::new(false));
    let thread_stop = stop.clone();
    let thread_paused = paused.clone();
    let thread = thread::Builder::new().name("synth-audio".into()).spawn(move || {
        let mut synth = match Synthesizer::from_toml_str(&patch) {
            Ok(synth) => synth,
            Err(error) => {
                let _ = ready.send(Err(io::Error::other(format!("Could not start synth audio: {error}"))));
                return;
            }
        };
        if ready.send(Ok((synth.sender(), synth.activity()))).is_err() { return; }
        if let Err(error) = synth.run_with_pause(
            || !thread_stop.load(Ordering::Relaxed), || thread_paused.load(Ordering::Relaxed),
        ) {
            eprintln!("Synth audio stopped: {error}");
        }
    })?;
    let (sender, activity) = startup.recv().map_err(io::Error::other)??;
    Ok(AudioPlayback { sender, activity, stop, paused, thread })
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> io::Result<()> {
    let args = Args::parse();
    let listener = TcpListener::bind((args.bind, args.port)).await?;
    let app = match args.instrument {
        Instrument::Quad => {
            let state = Arc::new(QuadState::new(&args.patch_dir)?);
            Router::new()
                .route("/", get(quad_index_html))
                .route("/style.css", get(quad_stylesheet))
                .route("/quad.js", get(quad_script))
                .route("/control", post(quad_control))
                .route("/preset", post(quad_load_preset))
                .route("/api/activity", get(quad_activity))
                .with_state(state)
        }
    };
    let address = listener.local_addr()?;
    if address.ip().is_unspecified() {
        println!("Listening on all IPv4 interfaces. Open http://<host-LAN-IP>:{}/", address.port());
    } else {
        println!("Open http://{address}/");
    }
    axum::serve(listener, app).await
}

#[cfg(test)]
#[path = "../tests/synth_web/control.rs"]
mod tests;

use std::io;
use std::net::Ipv4Addr;
use std::sync::mpsc::{sync_channel, SyncSender};
use std::thread;

use askama::Template;
use axum::extract::State;
use axum::http::{header, StatusCode};
use axum::response::Html;
use axum::routing::{get, post};
use axum::{Json, Router};
use clap::{Parser, ValueEnum};
use serde::Deserialize;
use synth::modules::{Parameter, RtMessage};
use synth::Synthesizer;
use tokio::net::TcpListener;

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
}

#[derive(Template)]
#[template(path = "quad/gui/index.html")]
struct QuadPage;

async fn quad_index() -> Result<Html<String>, StatusCode> {
    let page = QuadPage.render().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Html(page))
}

async fn quad_stylesheet() -> impl axum::response::IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        include_str!("../instruments/quad/gui/style.css"),
    )
}

async fn quad_script() -> impl axum::response::IntoResponse {
    (
        [(header::CONTENT_TYPE, "application/javascript; charset=utf-8")],
        include_str!("../instruments/quad/gui/quad.js"),
    )
}

#[derive(Deserialize)]
struct ControlMessage {
    id: String,
    value: f64,
}

fn quad_rt_message(message: ControlMessage) -> Result<RtMessage, StatusCode> {
    let ControlMessage { id, value } = message;
    match id.as_str() {
        "master-volume" if (0.0..=1.0).contains(&value) => Ok(RtMessage::new("master", Parameter::Gain(value))),
        "master-volume" => Err(StatusCode::BAD_REQUEST),
        _ => Err(StatusCode::NOT_FOUND),
    }
}

async fn quad_control(State(audio): State<SyncSender<RtMessage>>, Json(message): Json<ControlMessage>) -> Result<StatusCode, StatusCode> {
    let message = quad_rt_message(message)?;
    audio.try_send(message).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    Ok(StatusCode::NO_CONTENT)
}

fn start_audio(patch: &'static str) -> io::Result<SyncSender<RtMessage>> {
    let (ready, startup) = sync_channel(1);
    thread::Builder::new().name("synth-audio".into()).spawn(move || {
        let mut synth = match Synthesizer::from_toml_str(patch) {
            Ok(synth) => synth,
            Err(error) => {
                let _ = ready.send(Err(io::Error::other(format!("Could not start synth audio: {error}"))));
                return;
            }
        };
        if ready.send(Ok(synth.sender())).is_err() { return; }
        if let Err(error) = synth.run() {
            eprintln!("Synth audio stopped: {error}");
        }
    })?;
    startup.recv().map_err(io::Error::other)?
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> io::Result<()> {
    let args = Args::parse();
    let listener = TcpListener::bind((args.bind, args.port)).await?;
    let app = match args.instrument {
        Instrument::Quad => {
            let audio = start_audio(include_str!("../instruments/quad/glass_geometry.toml"))?;
            Router::new()
                .route("/", get(quad_index))
                .route("/style.css", get(quad_stylesheet))
                .route("/quad.js", get(quad_script))
                .route("/control", post(quad_control))
                .with_state(audio)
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

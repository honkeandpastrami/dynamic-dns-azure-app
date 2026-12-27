//! Azure Functions custom handler for the dynamic DNS app. The Functions host checks the function keys and forwards
//! each call here as JSON (see `host.rs`).

mod app;
mod dns;
mod host;
mod request;
mod telemetry;
#[cfg(test)]
mod testing;
mod validators;

use std::{env, error::Error, net::Ipv4Addr, sync::Arc};

use tokio::net::TcpListener;

use app::{App, BuildInfo, Config};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn Error>> {
    let port = match env::var("FUNCTIONS_CUSTOMHANDLER_PORT") {
        Ok(port) => port.parse()?,
        Err(_) => 8080,
    };
    // release.yml puts build.json next to the binary; it is absent in local dev.
    let build_info = BuildInfo::load(&env::current_exe()?.with_file_name("build.json"));
    let app = App::new(Config::from_env(), build_info);

    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
    axum::serve(listener, host::router(Arc::new(app))).await?;
    Ok(())
}

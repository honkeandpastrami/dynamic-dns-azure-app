use std::{env, error::Error, net::Ipv4Addr, sync::Arc};

use ddns::{
    app::{App, BuildInfo, Zone},
    host,
};
use tokio::net::TcpListener;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn Error>> {
    let port = match env::var("FUNCTIONS_CUSTOMHANDLER_PORT") {
        Ok(port) => port.parse()?,
        Err(_) => 8080,
    };
    let build_info = BuildInfo::load(&env::current_exe()?.with_file_name("build.json"));
    let app = App::new(Zone::from_env(), build_info);

    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
    axum::serve(listener, host::router(Arc::new(app))).await?;
    Ok(())
}

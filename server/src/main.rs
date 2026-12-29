//! The server's window: shows the code that the clients need, then passes on sealed messages.
use std::net::SocketAddr;
use std::path::PathBuf;
use versesquawk::codes::{Address, fingerprint_text, Code, Server};
use std::time::Duration;
use versesquawk::relay::{serve, Certificate, PORT, SEAT};
use versesquawk::update::Program;
use versesquawk::{vault, REMOTE_SERVERS};

/// Its version is not that of the client.
const ME: Program = Program { name: "versesquawk-server", version: env!("CARGO_PKG_VERSION") };

const USAGE: &str = "usage: versesquawk-server [--listen 127.0.0.1:8470] [--address URL] [--cloudflare] [--seat SECONDS] [--home FOLDER] [--no-update-check]
       versesquawk-server update
       versesquawk-server licences

  --listen      where to accept connections, HTTP and HTTPS on the same port. 0.0.0.0:8470 accepts
                them from other computers.
  --address     how the clients reach this server, such as https://example.org
  --cloudflare  accept only connections from Cloudflare or its tunnel on this computer, and limit each
                visitor by their own address
  --seat        how long a member who has lost the connection keeps the place in the squad. 300 if not given
  --home        where to keep the certificate
  --no-update-check  do not ask GitHub for a newer version, which it otherwise does at the start and
                every six hours

  update        downloads the newest version from GitHub and puts it in the place of this one. The
                server never does that by itself
  licences      shows the licences of this program and of all that is built into it";

/// Between two questions to GitHub.
const AGAIN: Duration = Duration::from_secs(6 * 3600);

fn main() {
    versesquawk::hear_ctrl_c();
    if let Err(why) = run() {
        eprintln!("{why}");
        std::process::exit(1);
    }
}

/// Says it once for each version. Nothing is downloaded.
fn watch_for_updates() {
    let mut known = None;
    loop {
        if let Ok(Some(version)) = ME.look() {
            if known.as_ref() != Some(&version) {
                println!("\nVersion {version} is out, and this is {}. To get it, run: versesquawk-server update\nThen start the server again. What is new in it: {}", ME.version, ME.page(&version));
                known = Some(version);
            }
        }
        std::thread::sleep(AGAIN);
    }
}

fn run() -> Result<(), String> {
    let mut listen = SocketAddr::from(([127, 0, 0, 1], PORT));
    let (mut address, mut home, mut cloudflare, mut seat) = (None, None, false, SEAT);
    let mut check = true;
    let mut args = std::env::args().skip(1);
    while let Some(name) = args.next() {
        match name.as_str() {
            "--cloudflare" => { cloudflare = true; continue }
            "--no-update-check" => { check = false; continue }
            "--version" => return Ok(ME.say_version()),
            "update" => return ME.update(),
            "licences" => return Ok(versesquawk::show_licences()),
            _ => {}
        }
        let value = args.next().ok_or(USAGE)?;
        match name.as_str() {
            "--listen" => listen = value.parse().map_err(|_| USAGE)?,
            "--address" => address = Some(value),
            "--seat" => seat = Duration::from_secs(value.parse().ok().filter(|s| (5..=3600).contains(s)).ok_or(USAGE)?),
            "--home" => home = Some(PathBuf::from(value)),
            _ => return Err(USAGE.into()),
        }
    }
    if !listen.ip().is_loopback() && !REMOTE_SERVERS {
        return Err("This build works on this computer only.".into());
    }
    if address.is_none() && (listen.ip().is_unspecified() || cloudflare) {
        return Err("Say with --address how the clients reach this server, such as https://example.org.".into());
    }
    let address = address.unwrap_or_else(|| format!("http://{listen}"));
    Address::read(&address)?;
    let file = home.map_or_else(|| vault::home("VerseSquawk Server", "Transponder Server"), Ok)?.join("certificate");
    let certificate = match vault::load(&file)? {
        Some(certificate) => certificate,
        None => {
            let new = Certificate::new()?;
            vault::save(&file, &new)?;
            new
        }
    };
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().map_err(|e| e.to_string())?;
    runtime.block_on(async {
        let listener = tokio::net::TcpListener::bind(listen).await.map_err(|e| format!("{listen} cannot be used: {e}"))?;
        let fingerprint = certificate.fingerprint();
        println!("VerseSquawk server, prototype. It cannot read what it passes on, and it stores nothing.\n");
        println!("Listens on   {listen}, HTTP and HTTPS{}", if cloudflare { ", through Cloudflare only" } else { "" });
        println!("Address      {address}");
        println!("Certificate  {}", fingerprint_text(&fingerprint));
        println!("\nServer code, for everybody who uses this server for the first time:\n\n{}\n", Code::Server(Server { address, fingerprint }).write());
        println!("Ctrl+C stops the server.");
        if check { std::thread::spawn(watch_for_updates); }
        tokio::select! {
            end = serve(listener, &certificate, cloudflare, seat) => end,
            _ = tokio::signal::ctrl_c() => Ok(()),
        }
    })
}

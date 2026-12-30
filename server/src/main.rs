//! The server's window: shows the code that the clients need, then passes on sealed messages.
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use versesquawk::codes::{fingerprint_text, Address, Code, Pass, Server};
use versesquawk::crypto::random;
use versesquawk::fit::{About, Part};
use std::time::Duration;
use versesquawk::relay::{serve, Certificate, Rules, PORT};
use versesquawk::update::{go_on_as, Program, TRIAL, TRIAL_GOOD};
use versesquawk::{vault, REMOTE_SERVERS};

/// Its version is not that of the client.
const ME: Program = Program { name: "versesquawk-server", version: env!("CARGO_PKG_VERSION") };

const USAGE: &str = "usage: versesquawk-server [--listen 127.0.0.1:8470] [--address URL] [--private] [--cloudflare] [--seat SECONDS] [--home FOLDER] [--no-auto-update] [--no-update-check]
       versesquawk-server new-code [--home FOLDER]
       versesquawk-server update
       versesquawk-server licences

  --listen      where to accept connections, HTTP and HTTPS on the same port. 0.0.0.0:8470 accepts
                them from other computers.
  --address     how the clients reach this server, such as https://example.org
  --private     let in only who has this server's code. Without it, the address and the certificate are
                enough, and those are no secret
  --cloudflare  accept only connections from Cloudflare or its tunnel on this computer, and limit each
                visitor by their own address
  --seat        how long a member who has lost the connection keeps the place in the squad. 300 if not given
  --home        where to keep the certificate
  --no-auto-update   only say when there is a newer version. Otherwise the server gets it by itself, if it
                is signed, and starts again with it. Squads go on after that
  --no-update-check  do not even ask GitHub, which it otherwise does at the start and every six hours

  new-code      makes the code of a private server worthless. At the next start it has a new one, which
                everybody needs who is to stay
  update        downloads the newest version from GitHub and puts it in the place of this one, for the
                next start
  licences      shows the licences of this program and of all that is built into it";

fn main() {
    versesquawk::hear_ctrl_c();
    // The runtime has ended here, and with it the port is free for the next one.
    let end = run().and_then(|next| match next {
        Some(program) => go_on_as(&program, &std::env::args_os().skip(1).collect::<Vec<_>>()),
        None => Ok(()),
    });
    if let Err(why) = end {
        eprintln!("{why}");
        std::process::exit(1);
    }
}

/// The pass of a private server. It is made once, and again after `new-code`.
fn pass(file: &Path) -> Result<Pass, String> {
    if let Some(pass) = vault::load(file)? { return Ok(pass) }
    let new = random();
    vault::save(file, &new)?;
    Ok(new)
}

fn new_code(file: &Path) -> Result<(), String> {
    match std::fs::remove_file(file) {
        Ok(()) => println!("The old code opens nothing any more as soon as this server is started again. The new one is shown then."),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => println!("This server has no private code. Start it with --private to give it one."),
        Err(e) => return Err(format!("{} cannot be removed: {e}", file.display())),
    }
    Ok(())
}

/// Returns the version that has to go on in place of this one, if there is one.
fn run() -> Result<Option<PathBuf>, String> {
    let mut listen = SocketAddr::from(([127, 0, 0, 1], PORT));
    let (mut address, mut home, mut private, mut renew) = (None, None, false, false);
    let mut rules = Rules { about: About::new(Part::Server, ME.version), ..Rules::default() };
    let (mut check, mut install, mut trial) = (true, true, false);
    let mut args = std::env::args().skip(1);
    while let Some(name) = args.next() {
        match name.as_str() {
            "--cloudflare" => { rules.cloudflare = true; continue }
            "--private" => { private = true; continue }
            "new-code" => { renew = true; continue }
            "--no-update-check" => { check = false; continue }
            "--no-auto-update" => { install = false; continue }
            TRIAL => { trial = true; continue }
            "--version" => { ME.say_version(); return Ok(None) }
            "update" => return ME.update().map(|()| None),
            "licences" => { versesquawk::show_licences(); return Ok(None) }
            _ => {}
        }
        let value = args.next().ok_or(USAGE)?;
        match name.as_str() {
            "--listen" => listen = value.parse().map_err(|_| USAGE)?,
            "--address" => address = Some(value),
            "--seat" => rules.seat = Duration::from_secs(value.parse().ok().filter(|s| (5..=3600).contains(s)).ok_or(USAGE)?),
            "--home" => home = Some(PathBuf::from(value)),
            _ => return Err(USAGE.into()),
        }
    }
    let home = home.map_or_else(|| vault::home("VerseSquawk Server", "Transponder Server"), Ok)?;
    if renew { return new_code(&home.join("pass")).map(|()| None) }
    if !listen.ip().is_loopback() && !REMOTE_SERVERS {
        return Err("This build works on this computer only.".into());
    }
    if address.is_none() && (listen.ip().is_unspecified() || rules.cloudflare) {
        return Err("Say with --address how the clients reach this server, such as https://example.org.".into());
    }
    let address = address.unwrap_or_else(|| format!("http://{listen}"));
    Address::read(&address)?;
    let file = home.join("certificate");
    if trial {
        // The version before asks, and still runs. Nothing is changed or made here.
        vault::load::<Certificate>(&file)?;
        if private { vault::load::<Pass>(&home.join("pass"))?; }
        println!("{TRIAL_GOOD}");
        return Ok(None);
    }
    if private { rules.pass = Some(pass(&home.join("pass"))?) }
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
        println!("Listens on   {listen}, HTTP and HTTPS{}", if rules.cloudflare { ", through Cloudflare only" } else { "" });
        println!("Address      {address}");
        println!("Certificate  {}", fingerprint_text(&fingerprint));
        println!("\nServer code, for everybody who uses this server for the first time{}:\n\n{}\n", if private { ". It is private: who has this code gets in, and nobody else" } else { "" }, Code::Server(Server { address, fingerprint, pass: rules.pass }).write());
        println!("Ctrl+C stops the server.");
        let (tell, renewed) = tokio::sync::oneshot::channel();
        if check {
            std::thread::spawn(move || tell.send(ME.stay_new(install, &std::env::args_os().skip(1).collect::<Vec<_>>())));
        }
        tokio::select! {
            end = serve(listener, &certificate, rules) => end.map(|()| None),
            Ok(program) = renewed => Ok(Some(program)),
            _ = tokio::signal::ctrl_c() => Ok(None),
        }
    })
}

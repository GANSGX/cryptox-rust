//! `key-log-auditor <адрес сервера> <файл> [--accept-generation N]`
//!
//! Код завершения: 0 все честно, 1 сервер недоступен или ошибка запуска, 2 нарушение.

use cryptox_proto::KeyLogAuditProto;
use key_log_auditor::{AuditError, follow};
use std::{path::PathBuf, process::ExitCode, time::Duration};

const USAGE: &str = "key-log-auditor <https://адрес-сервера> <файл> [--accept-generation N]";
const TIMEOUT: Duration = Duration::from_secs(30);
const MAX_REPLY_BYTES: u64 = 64 * 1024 * 1024;

struct Args {
    server: String,
    state: PathBuf,
    accepted_generation: Option<u64>,
}

fn parse(args: &[String]) -> Option<Args> {
    let (server, state, rest) = match args {
        [server, state, rest @ ..] => (server, state, rest),
        _ => return None,
    };
    let accepted_generation = match rest {
        [] => None,
        [flag, number] if flag == "--accept-generation" => Some(number.parse().ok()?),
        _ => return None,
    };
    Some(Args {
        server: server.trim_end_matches('/').to_string(),
        state: PathBuf::from(state),
        accepted_generation,
    })
}

fn fetch(agent: &ureq::Agent, server: &str, epoch: u64) -> Result<KeyLogAuditProto, AuditError> {
    let unavailable = |e: ureq::Error| AuditError::Unavailable(e.to_string());
    let raw = agent
        .get(format!("{server}/key-log/audit/{epoch}"))
        .call()
        .map_err(unavailable)?
        .body_mut()
        .with_config()
        .limit(MAX_REPLY_BYTES)
        .read_to_vec()
        .map_err(unavailable)?;
    KeyLogAuditProto::from_wire_bytes(&raw)
        .map_err(|_| cryptox_keylog::KeyLogError::Malformed.into())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(args) = parse(&args) else {
        eprintln!("{USAGE}");
        return ExitCode::from(1);
    };
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .build()
        .into();
    let result = follow(&args.state, args.accepted_generation, |epoch| {
        fetch(&agent, &args.server, epoch)
    });
    match result {
        Ok(size) => {
            println!("журнал честный, проверено записей: {size}");
            ExitCode::SUCCESS
        }
        Err(e @ (AuditError::Violation(_) | AuditError::NewGeneration { .. })) => {
            eprintln!("{e}");
            ExitCode::from(2)
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(1)
        }
    }
}

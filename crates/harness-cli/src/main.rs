use harness_core::{Config, Message, ProviderRequest, provider};
use std::io::{self, Read};
use std::path::PathBuf;

fn main() {
    if let Err(error) = run() {
        eprintln!("distance: {error}");
        std::process::exit(1);
    }
}

fn run() -> harness_core::Result<()> {
    let mut args = std::env::args().skip(1);
    let mut config_path = None;
    let mut prompt = Vec::new();
    let mut overrides = Config::default();
    let mut override_provider = false;
    let mut override_model = false;
    let mut override_workspace = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => {
                println!("distance harness {}", harness_core::VERSION);
                println!(
                    "Usage: harness-cli [--config PATH] [--provider NAME] [--model NAME] [--workspace PATH] [--mock] [PROMPT]"
                );
                println!(
                    "Without a prompt, reads stdin. Real providers require --features provider."
                );
                return Ok(());
            }
            "--config" => {
                config_path = Some(PathBuf::from(args.next().ok_or_else(|| {
                    harness_core::HarnessError::InvalidInput("--config needs a path".to_string())
                })?))
            }
            "--provider" => {
                overrides.provider = args.next().ok_or_else(|| {
                    harness_core::HarnessError::InvalidInput("--provider needs a name".to_string())
                })?;
                override_provider = true;
            }
            "--model" => {
                overrides.model = args.next().ok_or_else(|| {
                    harness_core::HarnessError::InvalidInput("--model needs a name".to_string())
                })?;
                override_model = true;
            }
            "--workspace" => {
                overrides.workspace = PathBuf::from(args.next().ok_or_else(|| {
                    harness_core::HarnessError::InvalidInput("--workspace needs a path".to_string())
                })?);
                override_workspace = true;
            }
            "--mock" => {
                overrides.provider = "mock".to_string();
                override_provider = true;
            }
            value if value.starts_with('-') => {
                return Err(harness_core::HarnessError::InvalidInput(format!(
                    "unknown option: {value}"
                )));
            }
            value => prompt.push(value.to_string()),
        }
    }
    let mut config = Config::load(config_path.as_deref())?;
    if override_provider {
        config.provider = overrides.provider;
    }
    if override_model {
        config.model = overrides.model;
    }
    if override_workspace {
        config.workspace = overrides.workspace;
    }
    config.validate()?;
    if prompt.is_empty() {
        let mut input = String::new();
        io::stdin().read_to_string(&mut input)?;
        prompt.push(input.trim().to_string());
    }
    let prompt = prompt.join(" ");
    if prompt.trim().is_empty() {
        return Err(harness_core::HarnessError::InvalidInput(
            "provide a prompt or pipe text to stdin".to_string(),
        ));
    }
    let model = provider::build_provider(&config)?;
    let request = ProviderRequest {
        messages: vec![Message::user(prompt)],
        reasoning_effort: config.reasoning_effort.clone(),
        ..ProviderRequest::default()
    };
    let response = if config.provider.eq_ignore_ascii_case("mock") {
        provider::block_on_ready(model.chat(request))??
    } else {
        #[cfg(feature = "provider")]
        {
            let runtime = harness_core::genai_provider::runtime()?;
            runtime.block_on(model.chat(request))?
        }
        #[cfg(not(feature = "provider"))]
        {
            return Err(harness_core::HarnessError::Config(
                "real providers require --features provider".to_string(),
            ));
        }
    };
    if let Some(reasoning) = response.reasoning {
        eprintln!("reasoning: {reasoning}");
    }
    println!("{}", response.text);
    Ok(())
}

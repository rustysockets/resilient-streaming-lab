use resilient_lab::*;
use std::env;

fn main() {
    if let Err(message) = run() {
        eprintln!("error: {message}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), String> {
    let mut scenario = String::from("recovery");
    let mut seed: u64 = 7;
    let mut frames: u64 = 64;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--scenario" => scenario = args.next().ok_or("--scenario needs a value")?,
            "--seed" => {
                seed = args
                    .next()
                    .ok_or("--seed needs a value")?
                    .parse()
                    .map_err(|_| "--seed must be an integer")?
            }
            "--frames" => {
                frames = args
                    .next()
                    .ok_or("--frames needs a value")?
                    .parse()
                    .map_err(|_| "--frames must be an integer")?
            }
            "--help" | "-h" => {
                print_help();
                return Ok(());
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    if frames == 0 {
        return Err("--frames must be greater than zero".into());
    }

    let sent: Vec<Frame> = (0..frames).map(Frame::new).collect();
    println!("{SCOPE}");

    match scenario.as_str() {
        "all" => {
            for name in ["clean", "lossy", "reordered", "recovery", "no-window"] {
                let (impairment, window) = case(name)?;
                run_case(name, impairment, window, seed, &sent);
            }
            run_events();
        }
        "events" => run_events(),
        name => {
            let (impairment, window) = case(name)?;
            run_case(name, impairment, window, seed, &sent);
        }
    }
    Ok(())
}

fn case(name: &str) -> Result<(Impairment, usize), String> {
    Ok(match name {
        "clean" => (Impairment::CLEAN, 8),
        "lossy" => (
            Impairment {
                drop_percent: 20,
                reorder_percent: 0,
                reorder_depth: 0,
            },
            8,
        ),
        "reordered" => (
            Impairment {
                drop_percent: 0,
                reorder_percent: 30,
                reorder_depth: 2,
            },
            8,
        ),
        "recovery" => (
            Impairment {
                drop_percent: 10,
                reorder_percent: 30,
                reorder_depth: 3,
            },
            8,
        ),
        "no-window" => (
            Impairment {
                drop_percent: 0,
                reorder_percent: 100,
                reorder_depth: 3,
            },
            0,
        ),
        other => return Err(format!("unknown scenario: {other}")),
    })
}

fn run_case(name: &str, impairment: Impairment, window: usize, seed: u64, sent: &[Frame]) {
    let received = transmit(sent, impairment, seed);
    let delivery = playout(sent, &received, window);
    let missing = missing(sent.len() as u64, &delivery.frames);
    println!("\nscenario: {name}");
    println!(
        "  impairment: drop={}% reorder={}% depth={}",
        impairment.drop_percent, impairment.reorder_percent, impairment.reorder_depth
    );
    println!(
        "  seed: {seed}; reorder window: {window}; frames: {}",
        sent.len()
    );
    println!(
        "  sent: {}, received: {}, delivered: {}",
        delivery.stats.sent, delivery.stats.received, delivery.stats.delivered
    );
    println!(
        "  duplicates: {}, out-of-order received: {}, skipped gaps: {}, late dropped: {}, pending: {}",
        delivery.stats.duplicates,
        delivery.stats.received_out_of_order,
        delivery.stats.skipped_gaps,
        delivery.stats.late_dropped,
        delivery.stats.pending_at_end
    );
    println!("  missing sequence numbers: {missing:?}");
}

fn run_events() {
    let mut log = EventLog::default();
    for sequence in 0..4u64 {
        let event = Event::new(format!("evt-{sequence}"), sequence, "observation");
        log.publish(event).expect("ordered unique event");
    }
    let duplicate = log.publish(Event::new("evt-2", 4, "observation"));
    let out_of_order = log.publish(Event::new("evt-9", 2, "observation"));

    println!("\nscenario: events");
    println!("  accepted: {}", log.len());
    println!("  duplicate publication: {duplicate:?}");
    println!("  out-of-order publication: {out_of_order:?}");
    println!("  replay order:");
    for event in log.replay() {
        println!(
            "    {} sequence={} kind={}",
            event.id, event.sequence, event.kind
        );
    }
}

fn print_help() {
    println!("resilient-lab [--scenario NAME] [--seed N] [--frames N]");
    println!("scenarios: clean, lossy, reordered, recovery, no-window, events, all");
}

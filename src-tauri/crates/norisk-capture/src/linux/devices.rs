use std::cell::RefCell;
use std::rc::Rc;

use anyhow::{anyhow, bail, Result};
use libpulse_binding::callbacks::ListResult;
use libpulse_binding::context::{Context, FlagSet, State};
use libpulse_binding::mainloop::standard::{IterateResult, Mainloop};
use libpulse_binding::operation::State as OperationState;
use norisk_ipc::AudioDeviceInfo;

#[derive(Default)]
struct Found {
    outputs: Vec<(String, String)>,
    inputs: Vec<(String, String)>,
    default_output: Option<String>,
    default_input: Option<String>,
}

pub struct Devices {
    pub outputs: Vec<AudioDeviceInfo>,
    pub microphones: Vec<AudioDeviceInfo>,
}

fn step(mainloop: &mut Mainloop) -> Result<()> {
    match mainloop.iterate(true) {
        IterateResult::Success(_) => Ok(()),
        IterateResult::Quit(_) => bail!("the sound server loop quit"),
        IterateResult::Err(error) => bail!("the sound server loop failed: {error}"),
    }
}

fn describe(entries: Vec<(String, String)>, default: Option<&str>) -> Vec<AudioDeviceInfo> {
    entries
        .into_iter()
        .map(|(id, name)| AudioDeviceInfo { is_default: default == Some(id.as_str()), id, name })
        .collect()
}

pub fn list() -> Result<Devices> {
    let mut mainloop = Mainloop::new().ok_or_else(|| anyhow!("could not create a sound server loop"))?;
    let mut context =
        Context::new(&mainloop, "NoRisk Clips").ok_or_else(|| anyhow!("could not talk to the sound server"))?;
    context.connect(None, FlagSet::NOAUTOSPAWN, None)?;
    loop {
        step(&mut mainloop)?;
        match context.get_state() {
            State::Ready => break,
            State::Failed | State::Terminated => bail!("the sound server refused the connection"),
            _ => {}
        }
    }

    let found = Rc::new(RefCell::new(Found::default()));
    let introspect = context.introspect();
    let server = {
        let found = found.clone();
        introspect.get_server_info(move |info| {
            let mut found = found.borrow_mut();
            found.default_output = info.default_sink_name.as_ref().map(|name| name.to_string());
            found.default_input = info.default_source_name.as_ref().map(|name| name.to_string());
        })
    };
    let sinks = {
        let found = found.clone();
        introspect.get_sink_info_list(move |result| {
            if let ListResult::Item(sink) = result {
                if let Some(name) = sink.name.as_ref() {
                    let label = sink.description.as_ref().map_or_else(|| name.to_string(), |d| d.to_string());
                    found.borrow_mut().outputs.push((name.to_string(), label));
                }
            }
        })
    };
    let sources = {
        let found = found.clone();
        introspect.get_source_info_list(move |result| {
            if let ListResult::Item(source) = result {
                if source.monitor_of_sink.is_some() {
                    return;
                }
                if let Some(name) = source.name.as_ref() {
                    let label = source.description.as_ref().map_or_else(|| name.to_string(), |d| d.to_string());
                    found.borrow_mut().inputs.push((name.to_string(), label));
                }
            }
        })
    };
    let running = |state: OperationState| state == OperationState::Running;
    while running(server.get_state()) || running(sinks.get_state()) || running(sources.get_state()) {
        step(&mut mainloop)?;
    }
    context.disconnect();

    let found = found.take();
    Ok(Devices {
        outputs: describe(found.outputs, found.default_output.as_deref()),
        microphones: describe(found.inputs, found.default_input.as_deref()),
    })
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "needs a running sound server"]
    fn lists_outputs_and_microphones() {
        let devices = super::list().expect("device list");
        assert!(!devices.outputs.is_empty());
        assert!(devices.outputs.iter().filter(|device| device.is_default).count() <= 1);
        assert!(devices.microphones.iter().all(|device| !device.id.ends_with(".monitor")));
        for device in devices.outputs.iter().chain(&devices.microphones) {
            println!("{} | {} | default {}", device.id, device.name, device.is_default);
        }
    }
}

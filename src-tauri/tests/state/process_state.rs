use noriskclient_launcher_v3_lib::state::process_state::ProcessState;

#[test]
fn a_process_is_active_until_it_has_ended() {
    for state in [ProcessState::Starting, ProcessState::Running, ProcessState::Stopping] {
        assert!(state.is_active(), "{state:?}");
    }
    for state in [ProcessState::Stopped, ProcessState::Crashed("exit code 1".into())] {
        assert!(!state.is_active(), "{state:?}");
    }
}

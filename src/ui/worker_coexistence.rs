use crate::hardware::coexistence::strip_exe_suffix;
use crate::hardware::{BiosTransport, CoexistenceDetector, ProcessTerminator, TelemetryProvider};
use crate::model::error::HardwareError;
use crate::service::MonitorService;
use crate::ui::worker_protocol::{ActionFeedback, FeedbackOrigin, WorkerCommand};

// OGH süreç sonlandırma komutunu işler / Dispatches OGH process termination worker commands
pub fn dispatch_coexistence_command<B, T, C>(
    service: &mut MonitorService<B, T, C>,
    terminator: Option<&dyn ProcessTerminator>,
    cmd: &WorkerCommand,
    elevated: bool,
) -> Option<ActionFeedback>
where
    B: BiosTransport,
    T: TelemetryProvider,
    C: CoexistenceDetector,
{
    match cmd {
        WorkerCommand::TerminateOghProcess { pid, name } => {
            Some(terminate_single_ogh(service, terminator, *pid, name, elevated))
        }
        WorkerCommand::TerminateConflictingOgh => {
            Some(terminate_conflicting_ogh(service, terminator, elevated))
        }
        _ => None,
    }
}

// Tekil OGH sürecini taze taramayla doğrulayıp sonlandırır / Verifies PID against fresh OGH scan before killing
pub fn terminate_single_ogh<B, T, C>(
    service: &mut MonitorService<B, T, C>,
    terminator: Option<&dyn ProcessTerminator>,
    pid: u32,
    name: &str,
    elevated: bool,
) -> ActionFeedback
where
    B: BiosTransport,
    T: TelemetryProvider,
    C: CoexistenceDetector,
{
    let Some(term) = terminator else {
        return unavailable_feedback();
    };
    let Some(target) = find_verified_ogh_target(service, pid, name) else {
        return ActionFeedback::err(
            "coexistence.feedback_not_allowed",
            Some(format!("{name} (PID {pid})")),
            FeedbackOrigin::Termination,
        );
    };
    map_single_outcome(term.terminate_pid(pid), &target, elevated)
}

fn find_verified_ogh_target<B, T, C>(
    service: &mut MonitorService<B, T, C>,
    pid: u32,
    name: &str,
) -> Option<crate::model::telemetry::CoexistenceProcess>
where
    B: BiosTransport,
    T: TelemetryProvider,
    C: CoexistenceDetector,
{
    // Sıkı güvenlik kilidi: yalnız anlık OGH taramasında doğrulanan PID sonlandırılabilir / Allowlist check
    let current = service.scan_coexistence_fresh();
    let expected_stem = strip_exe_suffix(name);
    current.processes.into_iter().find(|p| {
        p.pid == pid
            && (expected_stem.is_empty()
                || strip_exe_suffix(&p.name).eq_ignore_ascii_case(expected_stem))
    })
}

fn map_single_outcome(
    res: Result<(), HardwareError>,
    target: &crate::model::telemetry::CoexistenceProcess,
    elevated: bool,
) -> ActionFeedback {
    let label = format!("{} (PID {})", target.name, target.pid);
    match res {
        Ok(()) => ActionFeedback::ok(
            "coexistence.feedback_terminated_one",
            Some(label),
            FeedbackOrigin::Termination,
        ),
        Err(HardwareError::AccessDenied(_)) => ActionFeedback::err(
            "coexistence.feedback_access_denied",
            Some(label),
            denied_origin(elevated, target.is_conflict),
        ),
        Err(err) => ActionFeedback::err(
            "coexistence.feedback_terminate_failed",
            Some(format!("{label}: {err}")),
            FeedbackOrigin::Termination,
        ),
    }
}

fn unavailable_feedback() -> ActionFeedback {
    ActionFeedback::err(
        "coexistence.feedback_terminate_failed",
        None,
        FeedbackOrigin::Termination,
    )
}

// Yalnız aktif çakışan OGH süreçlerini (pasif servislere dokunmadan) sonlandırır / Terminates active conflicts only
pub fn terminate_conflicting_ogh<B, T, C>(
    service: &mut MonitorService<B, T, C>,
    terminator: Option<&dyn ProcessTerminator>,
    elevated: bool,
) -> ActionFeedback
where
    B: BiosTransport,
    T: TelemetryProvider,
    C: CoexistenceDetector,
{
    let Some(term) = terminator else {
        return unavailable_feedback();
    };
    let current = service.scan_coexistence_fresh();
    let targets: Vec<_> = current.processes.into_iter().filter(|p| p.is_conflict).collect();
    if targets.is_empty() {
        return ActionFeedback::ok(
            "coexistence.feedback_none_conflicting",
            None,
            FeedbackOrigin::Termination,
        );
    }
    let (terminated, denied, failed) = run_batch_termination(term, &targets);
    build_batch_feedback(targets.len(), terminated, denied, failed, elevated)
}

fn run_batch_termination(
    term: &dyn ProcessTerminator,
    targets: &[crate::model::telemetry::CoexistenceProcess],
) -> (usize, usize, usize) {
    let mut terminated = 0usize;
    let mut denied = 0usize;
    let mut failed = 0usize;
    for proc_item in targets {
        match term.terminate_pid(proc_item.pid) {
            Ok(()) => terminated += 1,
            Err(HardwareError::AccessDenied(_)) => denied += 1,
            Err(_) => failed += 1,
        }
    }
    (terminated, denied, failed)
}

fn build_batch_feedback(
    total: usize,
    terminated: usize,
    denied: usize,
    failed: usize,
    elevated: bool,
) -> ActionFeedback {
    if denied == 0 && failed == 0 {
        return ActionFeedback::ok(
            "coexistence.feedback_terminated_all",
            Some(terminated.to_string()),
            FeedbackOrigin::Termination,
        );
    }
    if terminated > 0 {
        let key = if denied > 0 {
            "coexistence.feedback_partial_denied"
        } else {
            "coexistence.feedback_terminate_failed"
        };
        let origin = if denied > 0 {
            denied_origin(elevated, true)
        } else {
            FeedbackOrigin::Conflict
        };
        return ActionFeedback::err(key, Some(format!("{terminated}/{total}")), origin);
    }
    if denied > 0 {
        return ActionFeedback::err(
            "coexistence.feedback_access_denied",
            Some(denied.to_string()),
            denied_origin(elevated, true),
        );
    }
    ActionFeedback::err(
        "coexistence.feedback_terminate_failed",
        Some(failed.to_string()),
        FeedbackOrigin::Conflict,
    )
}

fn denied_origin(elevated: bool, is_conflict: bool) -> FeedbackOrigin {
    if !elevated {
        FeedbackOrigin::Elevation
    } else if is_conflict {
        FeedbackOrigin::Conflict
    } else {
        FeedbackOrigin::Termination
    }
}

//! What `celobus plugin check` notes about a valid descriptor (not errors, not warnings): who reads a history or a
//! lake table without the entity's rules ([`crate::history::notes`]), an agent nobody may start, a job only its
//! plugin's own code may enqueue.

use crate::Descriptor;

/// Every note of the descriptor: (path, note), in the order the descriptor declares them.
pub fn notes(d: &Descriptor) -> Vec<(String, String)> {
    let mut out = crate::history::notes(d);
    out.extend(callers(d));
    out
}

/// An agent with no `callers` (nobody may start it or write to it) and a job with no `roles` and no schedule (only
/// the plugin's own code with no caller may enqueue it). Both are valid: a note says what they mean.
fn callers(d: &Descriptor) -> Vec<(String, String)> {
    let agents = d.agents.iter().filter(|a| a.callers.is_empty()).map(|a| {
        (
            format!("agents[{}].callers", a.name),
            format!(
                "nobody may start the agent {} or write to it: name its callers",
                a.name
            ),
        )
    });
    let jobs = d
        .jobs
        .iter()
        .filter(|j| j.roles.is_empty() && j.cron.is_empty())
        .map(|j| {
            (
                format!("jobs[{}].roles", j.name),
                format!(
                    "only the plugin's own code with no caller (a schedule, a job run as the system) may enqueue the job {}; \
                     an endpoint's caller and Run now are refused: name its roles to allow them",
                    j.name
                ),
            )
        });
    agents.chain(jobs).collect()
}

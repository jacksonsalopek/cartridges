use super::*;

impl Library {
    /// Persist only valid edges of one attempt. A handoff is a terminal
    /// dispatch result, never evidence of a running game. Store no failure
    /// strings because they may include confidential arguments or filenames.
    pub fn event(&self, event: &Event) -> Result<bool> {
        self.write(|| {
            let game = &event.game;
            let id = &event.attempt;
            let at = event.at.to_string();
            let last = self.db.query(
                "SELECT id,result,owner FROM attempts WHERE game=? ORDER BY rowid DESC LIMIT 1",
                &[game],
            )?;
            if event.outcome == Outcome::Requested {
                // Quitting never fabricates an end. A later launcher session
                // can still retry an attempt whose outcome remained unknown.
                if let Some(row) = last.first()
                    && field(row, 2)? == self.session
                    && matches!(field(row, 1)?, "requested" | "running")
                {
                    return Ok(false);
                }
                if id.is_empty()
                    || !self
                        .db
                        .query("SELECT 1 FROM attempts WHERE id=?", &[id])?
                        .is_empty()
                {
                    return Ok(false);
                }
                self.touch(game)?;
                self.db.query(
                    "INSERT INTO attempts(id,game,owner,requested,result) VALUES(?,?,?,?,'requested')",
                    &[id, game, &self.session, &at],
                )?;
                return Ok(true);
            }
            let Some(row) = last.first() else {
                return Ok(false);
            };
            if field(row, 0)? != id || field(row, 2)? != self.session {
                return Ok(false);
            }
            let status = match (field(row, 1)?, &event.outcome) {
                ("requested", Outcome::Failed(_)) => "failed",
                ("requested" | "running", Outcome::Timeout) => "timeout",
                ("requested", Outcome::Opened) => "opened",
                ("requested", Outcome::Started) => {
                    self.db.query(
                        "INSERT INTO sessions(attempt,evidence,start) VALUES(?,'process',?)",
                        &[id, &at],
                    )?;
                    self.db
                        .query("UPDATE games SET local_last=? WHERE id=?", &[&at, game])?;
                    "running"
                }
                ("running", Outcome::Finished(duration)) => {
                    let duration = i64::try_from(*duration)?.to_string();
                    self.db.query(
                        "UPDATE sessions SET end=?,seconds=? WHERE attempt=?",
                        &[&at, &duration, id],
                    )?;
                    self.db.query(
                        "UPDATE games SET local_seconds=coalesce(local_seconds,0)+? WHERE id=?",
                        &[&duration, game],
                    )?;
                    "finished"
                }
                _ => return Ok(false),
            };
            self.touch(game)?;
            self.db.query(
                "UPDATE attempts SET result=?,dispatched=coalesce(dispatched,?) WHERE id=?",
                &[status, &at, id],
            )?;
            Ok(true)
        })
    }
}

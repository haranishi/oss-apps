use super::{
    CloseStreamReq, ExecuteStreamReq, ReadFence, RemoteConnection, RemoteErrorKind, Stmt,
    StmtResult, StoreSqlStreamReq, StreamRequest, StreamResponse, execute_sql, expect_ok,
    sql_failure,
};
use crate::{Error, Result, TransactionBehavior};
use libsql_hrana::proto::{
    Batch, BatchCond, BatchStep, BatchStreamReq, PipelineRespBody, StreamResult, Value,
};
use reqwest::Url;

const FOREIGN_KEYS_SQL_ID: i32 = 0;

fn empty(result: &StmtResult) -> bool {
    result.cols.is_empty() && result.rows.is_empty()
}

fn empty_execute(response: &StreamResponse) -> bool {
    matches!(response, StreamResponse::Execute(result) if empty(&result.result))
}

/// COMMIT, then ROLLBACK only if COMMIT failed.
fn commit_or_rollback() -> StreamRequest {
    let step = |sql, condition| BatchStep {
        condition,
        stmt: Stmt::new(sql, false),
    };
    let commit_failed = BatchCond::Not {
        cond: Box::new(BatchCond::Ok { step: 0 }),
    };
    StreamRequest::Batch(BatchStreamReq {
        batch: Batch {
            steps: vec![step("COMMIT", None), step("ROLLBACK", Some(commit_failed))],
            replication_index: None,
        },
    })
}

pub(super) struct Stream {
    pipeline: Url,
    baton: Option<String>,
    // True only if the stream began under a fence and all its work was fenced.
    fenced: bool,
    pub(super) schema_changed: bool,
}

impl RemoteConnection {
    pub(crate) fn begin(&self, behavior: TransactionBehavior) -> Result<()> {
        self.ensure_usable()?;
        if self.active.borrow().is_some() {
            return Err(Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_ERROR),
                Some("remote database transaction already active".into()),
            ));
        }
        self.check_fence(!matches!(behavior, TransactionBehavior::Deferred))?;
        let sql = match behavior {
            TransactionBehavior::Deferred => "BEGIN DEFERRED",
            TransactionBehavior::Immediate => "BEGIN IMMEDIATE",
            TransactionBehavior::Exclusive => "BEGIN EXCLUSIVE",
            _ => return Err(RemoteErrorKind::Unsupported.error()),
        };
        let stream = self.open_stream(Some(sql))?;
        *self.active.borrow_mut() = Some(stream);
        Ok(())
    }

    pub(crate) fn finish(&self, commit: bool) -> Result<()> {
        self.ensure_usable()?;
        let mut stream = self
            .active
            .borrow_mut()
            .take()
            .ok_or_else(|| RemoteErrorKind::Unsupported.error())?;
        // Finish a refused commit with one rollback. A cleanup failure takes precedence.
        let fence_check = self.check_fence(commit && !stream.fenced);
        if commit && fence_check.is_ok() {
            let response = self
                .send(
                    &mut stream,
                    vec![
                        commit_or_rollback(),
                        StreamRequest::Close(CloseStreamReq {}),
                    ],
                    true,
                )
                .map_err(|_| RemoteErrorKind::OutcomeUnknown.error())?;
            let mut results = response.results.into_iter();
            let committed = results.next().unwrap();
            self.check_closed(results.next().unwrap())?;
            return self.commit_result(committed);
        }
        let response = self
            .send(&mut stream, vec![execute_sql("ROLLBACK", false)], false)
            .map_err(|_| RemoteErrorKind::OutcomeUnknown.error())?;
        if self
            .control_result(response.results.into_iter().next().unwrap())
            .is_err()
        {
            if !self.poisoned.get() {
                let _ = self.close(&mut stream);
            }
            self.poison();
            return Err(RemoteErrorKind::OutcomeUnknown.error());
        }
        self.close(&mut stream)?;
        fence_check
    }

    /// Send one request that cannot change data on its own closing stream.
    ///
    /// There is no foreign-key setup: callers use it only for Describe and for
    /// a SELECT that both the provider and the local inspection call read-only.
    /// Failures are returned as-is and still poison the connection; nothing
    /// is resent.
    pub(super) fn request_read(&self, request: StreamRequest) -> Result<StreamResponse> {
        self.ensure_usable()?;
        let response = self.pipeline_with(
            &self.transport.pipeline,
            None,
            vec![request, StreamRequest::Close(CloseStreamReq {})],
            true,
            true,
        )?;
        let mut results = response.results.into_iter();
        let result = expect_ok(results.next().unwrap());
        if expect_ok(results.next().unwrap()).is_err() {
            return self.invalid_response();
        }
        result
    }

    pub(super) fn request(
        &self,
        request: StreamRequest,
        read_only: bool,
    ) -> Result<StreamResponse> {
        self.request_with_rowid(request, false, read_only)
            .map(|(response, _)| response)
    }

    pub(super) fn request_with_rowid(
        &self,
        request: StreamRequest,
        read_rowid: bool,
        read_only: bool,
    ) -> Result<(StreamResponse, Option<i64>)> {
        self.ensure_usable()?;
        let may_mutate = !read_only;
        let mut requests = vec![request];
        if read_rowid {
            requests.push(execute_sql("SELECT last_insert_rowid()", true));
        }
        let (response, closing) = if self.active.borrow().is_some() {
            let response = {
                let mut active = self.active.borrow_mut();
                self.send(active.as_mut().unwrap(), requests, false)
                    .map_err(|_| RemoteErrorKind::OutcomeUnknown.error())?
            };
            (response, false)
        } else {
            let mut stream = self.open_stream(None)?;
            requests.push(StreamRequest::Close(CloseStreamReq {}));
            let response = self.send(&mut stream, requests, true).map_err(|error| {
                if may_mutate {
                    RemoteErrorKind::OutcomeUnknown.error()
                } else {
                    error
                }
            })?;
            (response, true)
        };
        let mut results = response.results.into_iter();
        let result = expect_ok(results.next().unwrap());
        let rowid = if read_rowid {
            let result = expect_ok(results.next().unwrap());
            let Ok(StreamResponse::Execute(result)) = result else {
                return self.invalid_response();
            };
            if result.result.cols.len() != 1 {
                return self.invalid_response();
            }
            let [row] = result.result.rows.as_slice() else {
                return self.invalid_response();
            };
            let [Value::Integer { value }] = row.values.as_slice() else {
                return self.invalid_response();
            };
            Some(*value)
        } else {
            None
        };
        if closing && expect_ok(results.next().unwrap()).is_err() {
            return self.invalid_response();
        }
        result.map(|response| (response, rowid))
    }

    fn open_stream(&self, begin: Option<&str>) -> Result<Stream> {
        // A v2 pipeline executes later statements after a known SQL error.
        // Only transaction control may accompany setup, never caller SQL.
        // Providers may close autocommit streams with no stored SQL. Retain
        // the query we actually use to check FK state, scoped to this stream.
        let mut requests = vec![
            StreamRequest::StoreSql(StoreSqlStreamReq {
                sql_id: FOREIGN_KEYS_SQL_ID,
                sql: "PRAGMA foreign_keys".into(),
            }),
            execute_sql("PRAGMA foreign_keys=ON", false),
            StreamRequest::Execute(ExecuteStreamReq {
                stmt: Stmt {
                    sql_id: Some(FOREIGN_KEYS_SQL_ID),
                    want_rows: Some(true),
                    ..Stmt::default()
                },
            }),
        ];
        if let Some(sql) = begin {
            requests.push(execute_sql(sql, false));
        }
        let setup = self
            .pipeline(&self.transport.pipeline, None, requests, false)
            .map_err(|error| {
                if begin.is_some() {
                    RemoteErrorKind::OutcomeUnknown.error()
                } else {
                    error
                }
            })?;
        let mut stream = Stream {
            pipeline: self.transport.next_pipeline(setup.base_url.as_deref())?,
            baton: setup.baton,
            fenced: ReadFence::active(),
            schema_changed: false,
        };
        let mut results = setup.results.into_iter();
        let stored = matches!(
            expect_ok(results.next().unwrap()),
            Ok(StreamResponse::StoreSql(_))
        );
        let enabled = expect_ok(results.next().unwrap()).is_ok();
        let checked = expect_ok(results.next().unwrap());
        let verified = matches!(checked, Ok(StreamResponse::Execute(ref result))
            if result.result.rows.len() == 1
                && result.result.rows[0].values.len() == 1
                && matches!(result.result.rows[0].values[0], Value::Integer { value: 1 }));
        let started = results.next().map(expect_ok).transpose();
        if !stored
            || !enabled
            || !verified
            || matches!(&started, Ok(Some(response)) if !empty_execute(response))
        {
            // BEGIN may have succeeded even if an earlier setup step failed.
            let _ = self.close(&mut stream);
            return self.invalid_response();
        }
        if let Err(error) = started {
            self.close(&mut stream)?;
            return Err(error);
        }
        Ok(stream)
    }

    fn control_result(&self, result: StreamResult) -> Result<()> {
        if empty_execute(&expect_ok(result)?) {
            Ok(())
        } else {
            self.invalid_response()
        }
    }

    /// Read the reply to [`commit_or_rollback`]. ROLLBACK succeeds only while
    /// the transaction is open, so its success proves that a failed COMMIT
    /// stored nothing. Without that proof the outcome is unknown.
    fn commit_result(&self, result: StreamResult) -> Result<()> {
        if let Ok(StreamResponse::Batch(batch)) = expect_ok(result) {
            let (results, errors) = (&batch.result.step_results, &batch.result.step_errors);
            match (results.as_slice(), errors.as_slice()) {
                ([Some(committed), None], [None, None]) if empty(committed) => return Ok(()),
                ([None, Some(undone)], [Some(error), None]) if empty(undone) => {
                    return Err(sql_failure(&error.code));
                }
                ([None, None], [Some(_), Some(_)]) => {}
                _ => return self.invalid_response(),
            }
        }
        self.poison();
        Err(RemoteErrorKind::OutcomeUnknown.error())
    }

    fn close(&self, stream: &mut Stream) -> Result<()> {
        let response = self
            .send(stream, vec![StreamRequest::Close(CloseStreamReq {})], true)
            .map_err(|_| RemoteErrorKind::OutcomeUnknown.error())?;
        self.check_closed(response.results.into_iter().next().unwrap())
    }

    fn check_closed(&self, result: StreamResult) -> Result<()> {
        if expect_ok(result).is_err() {
            self.poison();
            return Err(RemoteErrorKind::OutcomeUnknown.error());
        }
        Ok(())
    }

    fn send(
        &self,
        stream: &mut Stream,
        requests: Vec<StreamRequest>,
        closing: bool,
    ) -> Result<PipelineRespBody> {
        stream.fenced = stream.fenced && ReadFence::active();
        let response = self.pipeline(&stream.pipeline, stream.baton.take(), requests, closing)?;
        if response.base_url.is_some() {
            stream.pipeline = self.transport.next_pipeline(response.base_url.as_deref())?;
        }
        stream.baton.clone_from(&response.baton);
        Ok(response)
    }
}

impl Drop for RemoteConnection {
    fn drop(&mut self) {
        if !self.poisoned.get() && self.active.get_mut().is_some() {
            let _ = self.finish(false);
        }
    }
}

// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
use serde::Serialize;

/// Every failure the user can see: what went wrong, and what to do next.
#[derive(Debug, Clone, thiserror::Error, Serialize)]
#[error("{message} {hint}")]
pub struct AppError {
    pub code: &'static str,
    pub message: String,
    pub hint: String,
}

pub type Res<T> = Result<T, AppError>;

impl AppError {
    pub fn new(code: &'static str, message: impl Into<String>, hint: impl Into<String>) -> Self {
        Self { code, message: message.into(), hint: hint.into() }
    }
    pub fn internal(detail: impl std::fmt::Display) -> Self {
        tracing::error!(%detail, "internal error");
        Self::new("internal", "Something went wrong inside Filewren.", "Your documents were not changed. Try again, or restart Filewren.")
    }
    pub fn damaged(detail: impl std::fmt::Display) -> Self {
        tracing::warn!(%detail, "unreadable document");
        Self::new("damaged", "This file is damaged or uses an unusual structure.", "The original is kept as it is. Open it in another program to check it.")
    }
    pub fn cancelled() -> Self {
        Self::new("cancelled", "Stopped.", "Nothing that was finished has been undone.")
    }
    pub fn missing() -> Self {
        Self::new("missing", "That document is not in the archive any more.", "It may have been removed or its drawer locked.")
    }
}

impl From<lopdf::Error> for AppError {
    fn from(e: lopdf::Error) -> Self {
        AppError::damaged(e)
    }
}

impl From<serde_json::Error> for AppError {
    fn from(e: serde_json::Error) -> Self {
        AppError::internal(e)
    }
}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        use std::io::ErrorKind as K;
        tracing::warn!(error = %e, "io error");
        match e.kind() {
            K::NotFound => AppError::new("not_found", "That file or folder is no longer there.", "Check whether it was moved or renamed."),
            K::PermissionDenied => AppError::new("denied", "The system would not allow access to that file or folder.", "Close other programs using it, or choose another folder."),
            K::StorageFull => AppError::new("disk_full", "The disk is full.", "Free some space and try again. Nothing was filed halfway."),
            _ => AppError::new("io", "The file could not be read or written.", "Check that the drive is connected and the file is not open elsewhere."),
        }
    }
}

impl From<rusqlite::Error> for AppError {
    fn from(e: rusqlite::Error) -> Self {
        tracing::error!(error = %e, "catalogue");
        AppError::new("catalogue", "Filewren could not read or save its catalogue.", "Your documents are safe in their folders. Check that the disk is not full, then restart Filewren.")
    }
}

use crate::api::models::{LoginMode, LoginModeAnswer};
use axum::Json;
#[utoipa::path(get, path = "/api/auth/login-mode", operation_id = "readLoginMode",
    description = "Answered only by a server without sign-in for people, so a browser or the command line can say so instead of offering a password.",
    responses((status = 200, body = LoginModeAnswer), (status = 404, description = "People sign in on this server")))]
pub(in crate::api) async fn keys_only_mode() -> Json<LoginModeAnswer> {
    Json(LoginModeAnswer {
        login_mode: LoginMode::Keys,
    })
}

use crate::api::{
    _helpers::browser::browser_guard::check_request,
    main::{transport::_deny::deny, transport::_private_cache_control::private_cache_control},
    models::{BrowserNames, BrowserOrigin},
};
use axum::{
    Extension,
    extract::{Request, State},
    http::{HeaderValue, header},
    middleware::Next,
    response::Response,
};
use dagnet_api::api::errors::ApiError;
/// Refuses a trusted peer under another site's `Host`, as a DNS-rebinding page sends, then checks writes.
pub(in crate::api) async fn guard(
    State(names): State<BrowserNames>,
    Extension(origin): Extension<BrowserOrigin>,
    mut request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let (context, allowed) = check_request(&request, &origin, names)?;
    let mut response = if !allowed {
        deny(&context)?
    } else {
        request.extensions_mut().insert(context);
        next.run(request).await
    };
    private_cache_control(&mut response);
    response.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    Ok(response)
}

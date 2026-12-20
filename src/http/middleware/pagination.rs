use laravel::http::{Next, middleware};
use laravel::prelude::*;

/// Keeps one address per page of a list: `?page=1` redirects to the address without it, and a page number that
/// isn't a plain positive number (`0`, `02`, `two`, or two of them) isn't found. A page past the last one is the
/// list's own 404...
#[middleware]
pub async fn canonical_page(request: Request, next: Next) -> laravel::Result<Response> {
    let query = request.uri().query().unwrap_or_default();
    let (pages, rest): (Vec<&str>, Vec<&str>) = query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .partition(|pair| pair.split_once('=').map_or(*pair, |(key, _)| key) == "page");

    match pages.as_slice() {
        [] => Ok(next.run(request).await),
        ["page=1"] => {
            let path = request.path();
            let target = if rest.is_empty() {
                path.to_owned()
            } else {
                format!("{path}?{}", rest.join("&"))
            };
            Ok(Redirect::to(target).permanent().into_response())
        }
        [page] if page.strip_prefix("page=").is_some_and(is_page_number) => Ok(next.run(request).await),
        _ => laravel::abort!(404),
    }
}

fn is_page_number(value: &str) -> bool {
    !value.is_empty() && !value.starts_with('0') && value.len() <= 9 && value.bytes().all(|byte| byte.is_ascii_digit())
}

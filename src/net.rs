use block2::RcBlock;
use objc2_foundation::{
    NSArray, NSData, NSError, NSHTTPURLResponse, NSMutableURLRequest, NSString, NSURL,
    NSURLComponents, NSURLQueryItem, NSURLResponse, NSURLSession,
};
use serde_json::Value;

pub fn get(url: &str, query: &[(&str, &str)], done: impl Fn(Option<Value>) + Send + 'static) {
    let Some(parts) = NSURLComponents::componentsWithString(&NSString::from_str(url)) else {
        return done(None);
    };
    if !query.is_empty() {
        let items: Vec<_> = query
            .iter()
            .map(|(name, value)| {
                NSURLQueryItem::queryItemWithName_value(
                    &NSString::from_str(name),
                    Some(&NSString::from_str(value)),
                )
            })
            .collect();
        parts.setQueryItems(Some(&NSArray::from_retained_slice(&items)));
    }
    let Some(url) = parts.URL() else {
        return done(None);
    };
    let request = NSMutableURLRequest::requestWithURL(&url);
    let agent = concat!("Skerry/", env!("CARGO_PKG_VERSION"));
    request.setValue_forHTTPHeaderField(
        Some(&NSString::from_str(agent)),
        &NSString::from_str("User-Agent"),
    );
    let finished = RcBlock::new(
        move |data: *mut NSData, response: *mut NSURLResponse, _: *mut NSError| {
            let success = unsafe { response.as_ref() }
                .and_then(|response| response.downcast_ref::<NSHTTPURLResponse>())
                .is_some_and(|response| response.statusCode() == 200);
            let data = unsafe { data.as_ref() }.filter(|_| success);
            done(data.and_then(|data| serde_json::from_slice(&data.to_vec()).ok()));
        },
    );
    unsafe {
        NSURLSession::sharedSession().dataTaskWithRequest_completionHandler(&request, &finished)
    }
    .resume();
}

pub fn open(url: &str) {
    if let Some(url) = NSURL::URLWithString(&NSString::from_str(url)) {
        objc2_app_kit::NSWorkspace::sharedWorkspace().openURL(&url);
    }
}

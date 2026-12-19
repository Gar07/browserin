/// Perchance-hosted AI generators used by the built-in AI assistant.
/// Loaded via the `null.perchance.org` redirector so each generator is
/// the top-level frame (its DOM/JS API is then reachable from the shell
/// in the text generator's case).
pub const AI_TEXT_GENERATOR_URL: &str = "https://null.perchance.org/browserin-text-generator";
pub const AI_IMAGE_GENERATOR_URL: &str = "https://null.perchance.org/browserin-img-generator";

/// Canonical generator hosts (`<publicId>.perchance.org`): the
/// Perchance shell only fully enables a generator as the top
/// frame on its canonical subdomain host. Its headless escape
/// hatch — `navigator.webdriver === true` (spoofed by
/// `AI_WEBDRIVER_SPOOF_JS`) plus `allow_direct_iframe_view` in
/// the URL — keeps the shell document instead of redirecting
/// to the perchance.org parent page, where the generator API
/// lives in an iframe our shell poll cannot reach. Navigating
/// the hidden controllers straight to the canonical hosts
/// avoids the null.perchance.org redirector stub, whose poll
/// state can stall before the generator ever becomes ready.
/// The ids are the two AI generators' published public ids;
/// if a generator is ever forked/republished (new id), the
/// poll-reported `generatorPublicId` retry in the state
/// handlers retargets navigation automatically.
pub(super) const AI_TEXT_PUBLIC_ID: &str = "b458126d0063e59d40236d84016ba3aa";
pub(super) const AI_IMAGE_PUBLIC_ID: &str = "f88012f55d02b4b173306034d96e3566";
pub(super) const AI_TEXT_HIDDEN_URL: &str =
    "https://b458126d0063e59d40236d84016ba3aa.perchance.org/browserin-text-generator?allow_direct_iframe_view=1";
pub(super) const AI_IMAGE_HIDDEN_URL: &str =
    "https://f88012f55d02b4b173306034d96e3566.perchance.org/browserin-img-generator?allow_direct_iframe_view=1";

/// Document-created script for the hidden AI controllers: reports
/// `navigator.webdriver === true` so the Perchance shell honors
/// `allow_direct_iframe_view` (see `AI_TEXT_HIDDEN_URL`). Top
/// frame only: the shell check runs in the top document, and
/// spoofing subframes would poison fingerprinting (e.g. the
/// image embed's Cloudflare Turnstile verification, which must
/// see the genuine webdriver value).
pub(super) const AI_WEBDRIVER_SPOOF_JS: &str = r#"(function(){try{if(window.top!==window)return;}catch(e){return;}try{Object.defineProperty(Navigator.prototype,'webdriver',{get:function(){return true;},configurable:true});}catch(e){try{Object.defineProperty(navigator,'webdriver',{value:true,configurable:true});}catch(_){}}})();"#;

/// Size of the temporary visible surface shown for the hidden
/// image controller while a generation runs (see
/// `BrowserWindow::set_ai_image_visible`).
pub(super) const AI_IMAGE_VISIBLE_W_DIP: f32 = 480.0;
pub(super) const AI_IMAGE_VISIBLE_H_DIP: f32 = 360.0;

/// Bottom-left rect inside `vp` for the temporarily visible
/// image controller: at most the preferred size, shrunk to fit
/// small viewports, never empty.

pub(super) const AI_TEXT_POLLER_JS: &str = r#"(function(){if(window.__brAiPoll)return;window.__brAiPoll=1;var last='';setInterval(function(){try{var bt=window.browserinText;var st=bt?bt.getStatus():'',out=bt?bt.getOutput():'';var plugin=false;try{plugin=typeof root!=='undefined'&&typeof root.generateText==='function';}catch(e){}var key=st+'|'+out+'|'+plugin;if(key!==last){last=key;if(window.chrome&&window.chrome.webview){window.chrome.webview.postMessage({kind:'roletab_ai_text_state',status:st,output:out,ready:!!bt,plugin:plugin,href:location.href,publicId:window.generatorPublicId||'',webdriver:navigator.webdriver===true});}}}catch(e){}},400);})();"#;

/// Poller injected into the hidden image-generator controller: on a
/// finished state it posts the generated data URLs to the shell.
pub(super) const AI_IMAGE_POLLER_JS: &str = r#"(function(){if(window.__brAiPoll)return;window.__brAiPoll=1;var last='';function grab(){try{if(window.imgGen&&typeof window.imgGen.getImages==='function')return window.imgGen.getImages()||[];}catch(e){}try{return Array.from(document.querySelectorAll('img.generated-image')).map(function(i){return{dataUrl:i.src,src:i.src};});}catch(e){return[];}}setInterval(async function(){try{var el=document.querySelector('[data-testid="status"]');var st=el?el.dataset.state:'';if(st==='generating'){var gi=grab();if(gi.length&&gi[0].dataUrl&&gi[0].dataUrl.indexOf('data:')===0&&window.chrome&&window.chrome.webview){window.chrome.webview.postMessage({kind:'roletab_ai_image_done',status:'done',images:gi.map(function(i){return i.dataUrl||i.src||'';})});return;}}if(!st||st===last)return;last=st;var imgs=[];if(st==='done'||st==='stopped'||st==='error'){imgs=grab();var tries=0;while(!imgs.length&&tries<15){await new Promise(function(r){setTimeout(r,400);});imgs=grab();tries++;}}if(window.chrome&&window.chrome.webview){window.chrome.webview.postMessage({kind:'roletab_ai_image_state',status:st,ready:!!window.imgGen,plugin:window.__imgGenReady===true,href:location.href,publicId:window.generatorPublicId||'',webdriver:navigator.webdriver===true});if(st==='done'||st==='stopped'||st==='error'){window.chrome.webview.postMessage({kind:'roletab_ai_image_done',status:st,images:imgs.map(function(i){return i.dataUrl||i.src||'';})});}}}catch(e){}},600);})();"#;

/// Shell-driven poll script for the hidden text controller. Returns
/// a JSON string describing generator readiness + current status/
/// output. Executed periodically by the shell (Win32 timer) via
/// `execute_script_with_result`, so it does not depend on in-page
/// timers, which Chromium throttles in hidden/occluded pages.
pub(super) const AI_TEXT_POLL_JS: &str = r#"(function(){try{if(!window.browserinText)return JSON.stringify({kind:'ai_text_poll',status:'',output:'',ready:false,plugin:false,href:location.href,publicId:window.generatorPublicId||'',webdriver:navigator.webdriver===true});var plugin=false;try{plugin=typeof root!=='undefined'&&typeof root.generateText==='function';}catch(e){}return JSON.stringify({kind:'ai_text_poll',status:window.browserinText.getStatus()||'',output:window.browserinText.getOutput()||'',ready:true,plugin:plugin,href:location.href,publicId:window.generatorPublicId||'',webdriver:navigator.webdriver===true});}catch(e){return JSON.stringify({kind:'ai_text_poll',status:'error',output:String(e&&e.message||e),ready:false,plugin:false,href:'',publicId:''});}})()"#;

/// Shell-driven poll script for the hidden image controller.
pub(super) const AI_IMAGE_POLL_JS: &str = r#"(function(){try{var api=window.imgGen;if(!api)return JSON.stringify({kind:'ai_image_poll',status:'',ready:false,plugin:false,images:[],href:location.href,publicId:window.generatorPublicId||'',webdriver:navigator.webdriver===true});var plugin=false;try{plugin=window.__imgGenReady===true;}catch(e){}var st='';try{var el=document.querySelector('[data-testid=status]');st=el?el.dataset.state:'';}catch(e){}if(!st){try{st=api.getState().state||'';}catch(e){}}var imgs=[];if(st==='done'||st==='stopped'||st==='generating'){try{imgs=(api.getImages()||[]).map(function(i){return i.dataUrl||i.src||'';}).filter(function(s){return s.indexOf('data:')===0;});}catch(e){}}var note='';try{note=String(el?el.textContent:'').trim().slice(0,40);}catch(e){}try{note+=' |ifr:'+document.querySelectorAll('iframe.text-to-image-plugin-image-iframe').length;}catch(e){}return JSON.stringify({kind:'ai_image_poll',status:st||'',ready:true,plugin:plugin,images:imgs,note:note,href:location.href,publicId:window.generatorPublicId||'',webdriver:navigator.webdriver===true});}catch(e){return JSON.stringify({kind:'ai_image_poll',status:'error',ready:false,plugin:false,images:[],href:'',publicId:''});}})()"#;


//! WebView2 lives on the STA window thread. Keep the 1.x origin and user-data
//! directory so existing theme, filters, last-page state and prices survive.
use anyhow::{Context, Result};
use std::{path::Path, sync::mpsc};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::{
        Foundation::{HWND, RECT},
        UI::Shell::SHCreateStreamOnFileEx,
    },
    core::{HSTRING, Interface, PCWSTR, PWSTR, w},
};
use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;
const PAGE: &str = "https://orbit.invalid/index.html";

pub struct Panel {
    ctrl: ICoreWebView2Controller,
    web: ICoreWebView2,
    pub messages: mpsc::Receiver<String>,
}
impl Drop for Panel {
    fn drop(&mut self) {
        unsafe {
            let _ = self.ctrl.Close();
        }
    }
}
impl Panel {
    pub fn new(hwnd: HWND, profile: &Path, ui: &Path, notify: u32, bg: u32) -> Result<Self> {
        let (tx, rx) = mpsc::channel();
        let data = HSTRING::from(profile.as_os_str());
        CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
            Box::new(move |cb| unsafe {
                CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &data, None, &cb)
                    .map_err(webview2_com::Error::WindowsError)
            }),
            Box::new(move |err, env| {
                err?;
                let _ = tx.send(env);
                Ok(())
            }),
        )?;
        let env = rx.recv()?.context("WebView2 environment unavailable")?;
        let (tx, rx) = mpsc::channel();
        CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
            Box::new(move |cb| unsafe {
                env.CreateCoreWebView2Controller(hwnd, &cb)
                    .map_err(webview2_com::Error::WindowsError)
            }),
            Box::new(move |err, ctrl| {
                err?;
                let _ = tx.send(ctrl);
                Ok(())
            }),
        )?;
        let ctrl = rx.recv()?.context("WebView2 controller unavailable")?;
        let (tx, messages) = mpsc::channel();
        unsafe {
            let web = ctrl.CoreWebView2()?;
            let settings = web.Settings()?;
            settings.SetAreDefaultContextMenusEnabled(false)?;
            settings.SetAreDevToolsEnabled(false)?;
            settings.SetIsZoomControlEnabled(false)?;
            settings.SetIsStatusBarEnabled(false)?;
            settings
                .cast::<ICoreWebView2Settings3>()?
                .SetAreBrowserAcceleratorKeysEnabled(false)?;
            settings
                .cast::<ICoreWebView2Settings5>()?
                .SetIsPinchZoomEnabled(false)?;
            web.cast::<ICoreWebView2_3>()?
                .SetVirtualHostNameToFolderMapping(
                    w!("orbit.invalid"),
                    &HSTRING::from(ui.as_os_str()),
                    COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_DENY,
                )?;
            let mut token = 0;
            web.add_NavigationStarting(
                &NavigationStartingEventHandler::create(Box::new(|_, args| {
                    if let Some(args) = args {
                        let mut uri = PWSTR::null();
                        args.Uri(&mut uri)?;
                        if CoTaskMemPWSTR::from(uri).to_string() != PAGE {
                            args.SetCancel(true)?;
                        }
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            web.add_NewWindowRequested(
                &NewWindowRequestedEventHandler::create(Box::new(|_, args| {
                    if let Some(args) = args {
                        args.SetHandled(true)?;
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            web.add_WebMessageReceived(
                &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut uri = PWSTR::null();
                        args.Source(&mut uri)?;
                        if CoTaskMemPWSTR::from(uri).to_string() != PAGE {
                            return Ok(());
                        }
                        let mut raw = PWSTR::null();
                        if args.TryGetWebMessageAsString(&mut raw).is_ok() {
                            let msg = CoTaskMemPWSTR::from(raw).to_string();
                            if msg.len() <= 1024 && tx.send(msg).is_ok() {
                                PostMessageW(hwnd.0, notify, 0, 0);
                            }
                        }
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            let panel = Panel {
                ctrl,
                web,
                messages,
            };
            panel.background(bg);
            panel.ctrl.SetIsVisible(true)?;
            panel.web.Navigate(&HSTRING::from(PAGE))?;
            Ok(panel)
        }
    }
    pub fn bounds(&self, width: i32, height: i32) {
        unsafe {
            let _ = self.ctrl.SetBounds(RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: height,
            });
            let _ = self.ctrl.NotifyParentWindowPositionChanged();
        }
    }
    pub fn background(&self, rgb: u32) {
        unsafe {
            if let Ok(ctrl) = self.ctrl.cast::<ICoreWebView2Controller2>() {
                let _ = ctrl.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR {
                    A: 255,
                    R: (rgb >> 16) as u8,
                    G: (rgb >> 8) as u8,
                    B: rgb as u8,
                });
            }
        }
    }
    pub fn focus(&self) {
        unsafe {
            let _ = self
                .ctrl
                .MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
        }
    }
    pub fn post(&self, s: &str) -> Result<()> {
        unsafe {
            self.web.PostWebMessageAsString(&HSTRING::from(s))?;
        }
        Ok(())
    }
    pub fn json(&self, s: &str) -> Result<()> {
        unsafe {
            self.web.PostWebMessageAsJson(&HSTRING::from(s))?;
        }
        Ok(())
    }

    // Only used by --preview with synthetic data in a separate profile.
    pub fn eval(&self, script: &str) -> Result<String> {
        let (tx, rx) = mpsc::channel();
        let web = self.web.clone();
        let js = HSTRING::from(script);
        ExecuteScriptCompletedHandler::wait_for_async_operation(
            Box::new(move |cb| unsafe {
                web.ExecuteScript(&js, &cb)
                    .map_err(webview2_com::Error::WindowsError)
            }),
            Box::new(move |err, value| {
                err?;
                let _ = tx.send(value);
                Ok(())
            }),
        )?;
        Ok(rx.recv()?)
    }
    pub fn capture(&self, path: &Path) -> Result<()> {
        let output = unsafe {
            SHCreateStreamOnFileEx(&HSTRING::from(path.as_os_str()), 0x1011, 0, true, None)?
        };
        let web = self.web.clone();
        CapturePreviewCompletedHandler::wait_for_async_operation(
            Box::new(move |cb| unsafe {
                web.CapturePreview(COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG, &output, &cb)
                    .map_err(webview2_com::Error::WindowsError)
            }),
            Box::new(|err| err),
        )?;
        Ok(())
    }
}

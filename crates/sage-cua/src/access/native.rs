use super::*;
use windows::{
    core::{Result as WinResult, BSTR},
    Win32::{
        Foundation::HWND,
        System::{Com::*, Variant::VARIANT},
        UI::Accessibility::*,
    },
};
use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

pub fn foreground() -> isize {
    unsafe { GetForegroundWindow() as isize }
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

// Keep the client and all element pointers on the same non-UI MTA thread.
fn with_client<T>(run: impl FnOnce(&IUIAutomation2) -> Result<T, String>) -> Result<T, String> {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED)
            .ok()
            .map_err(|e| e.to_string())?;
        let _apartment = Apartment;
        let client: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| e.to_string())?;
        client
            .SetConnectionTimeout(750)
            .map_err(|e| e.to_string())?;
        client
            .SetTransactionTimeout(900)
            .map_err(|e| e.to_string())?;
        run(&client)
    }
}

pub fn password_focused() -> Result<bool, String> {
    with_client(|client| unsafe {
        client
            .GetFocusedElement()
            .and_then(|el| el.CurrentIsPassword())
            .map(|b| b.as_bool())
            .map_err(|_| "Cannot verify focused field.".into())
    })
}

#[allow(non_upper_case_globals)]
fn role(id: UIA_CONTROLTYPE_ID) -> &'static str {
    match id {
        UIA_ButtonControlTypeId => "button",
        UIA_EditControlTypeId => "edit",
        UIA_HyperlinkControlTypeId => "link",
        UIA_CheckBoxControlTypeId => "checkbox",
        UIA_RadioButtonControlTypeId => "radio",
        UIA_ComboBoxControlTypeId => "combo",
        UIA_MenuItemControlTypeId => "menuitem",
        UIA_ListItemControlTypeId => "listitem",
        UIA_TabItemControlTypeId => "tab",
        UIA_TreeItemControlTypeId => "treeitem",
        UIA_TextControlTypeId => "text",
        UIA_DocumentControlTypeId => "document",
        UIA_SplitButtonControlTypeId => "splitbutton",
        UIA_DataItemControlTypeId => "row",
        UIA_WindowControlTypeId => "window",
        UIA_CustomControlTypeId => "custom",
        _ => "other",
    }
}

struct Snapshot {
    controls: Vec<Control>,
    elements: Vec<IUIAutomationElement>,
}

unsafe fn scan(
    client: &IUIAutomation2,
    root: &IUIAutomationElement,
    document: bool,
) -> WinResult<Snapshot> {
    let request = client.CreateCacheRequest()?;
    for property in [
        UIA_ControlTypePropertyId,
        UIA_IsPasswordPropertyId,
        UIA_BoundingRectanglePropertyId,
        UIA_NamePropertyId,
        UIA_IsEnabledPropertyId,
        UIA_IsOffscreenPropertyId,
    ] {
        request.AddProperty(property)?;
    }
    let condition = if document {
        client.CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &VARIANT::from(UIA_DocumentControlTypeId.0),
        )?
    } else {
        client.CreatePropertyCondition(UIA_IsOffscreenPropertyId, &VARIANT::from(false))?
    };
    let found = root.FindAllBuildCache(TreeScope_Descendants, &condition, &request)?;
    let mut result = Snapshot {
        controls: vec![],
        elements: vec![],
    };
    let count = found.Length()?;
    if count > 4096 {
        return Err(windows::core::Error::new(
            windows::Win32::Foundation::E_FAIL,
            "Too many visible controls. Narrow the window.",
        ));
    }
    for i in 0..count {
        let e = found.GetElement(i)?;
        if e.CachedIsPassword()?.as_bool() || e.CachedIsOffscreen()?.as_bool() {
            continue;
        }
        let rect = e.CachedBoundingRectangle()?;
        if rect.right <= rect.left || rect.bottom <= rect.top {
            continue;
        }
        let kind = role(e.CachedControlType()?);
        let name = e.CachedName()?.to_string();
        if !document && (name.trim().is_empty() || name.len() > 512) {
            continue;
        }
        result.controls.push(Control {
            name,
            role: kind.into(),
            enabled: e.CachedIsEnabled()?.as_bool(),
            bounds: [
                rect.left,
                rect.top,
                rect.right.saturating_sub(rect.left),
                rect.bottom.saturating_sub(rect.top),
            ],
        });
        result.elements.push(e);
    }
    Ok(result)
}

/// A window handle alone does not identify a tab. Copy the UI Automation runtime ID
/// while still on the COM thread and release the provider-owned array on every path.
fn document_id(el: &IUIAutomationElement) -> Result<Vec<i32>, String> {
    use windows::Win32::System::Ole::*;
    struct Array(*mut SAFEARRAY);
    impl Drop for Array {
        fn drop(&mut self) {
            unsafe {
                let _ = SafeArrayDestroy(self.0);
            }
        }
    }
    unsafe {
        let raw = el.GetRuntimeId().map_err(|e| e.to_string())?;
        if raw.is_null() {
            return Err("Missing browser document ID.".into());
        }
        let _owner = Array(raw);
        if SafeArrayGetDim(raw) != 1 || SafeArrayGetElemsize(raw) != 4 {
            return Err("Unsupported browser document ID.".into());
        }
        let lo = SafeArrayGetLBound(raw, 1).map_err(|e| e.to_string())?;
        let hi = SafeArrayGetUBound(raw, 1).map_err(|e| e.to_string())?;
        if lo > hi || hi.abs_diff(lo) >= 128 {
            return Err("Invalid browser document ID.".into());
        }
        let mut id = vec![el.CurrentProcessId().map_err(|e| e.to_string())?];
        for i in lo..=hi {
            let mut n = 0i32;
            SafeArrayGetElement(raw, &i, (&mut n as *mut i32).cast()).map_err(|e| e.to_string())?;
            id.push(n);
        }
        Ok(id)
    }
}

// A page may contain nested documents (iframes). Only a single top-level
// document is acceptable. A split view with two visible roots is ambiguous.
fn browser_root(
    client: &IUIAutomation2,
    window: &IUIAutomationElement,
) -> Result<IUIAutomationElement, String> {
    let (_, process) = sage_windows::get_active_window_summary();
    if !matches!(
        process.unwrap_or_default().to_ascii_lowercase().as_str(),
        "msedge.exe" | "chrome.exe" | "brave.exe" | "firefox.exe" | "vivaldi.exe" | "opera.exe"
    ) {
        return Err("Focus a supported browser first.".into());
    }
    let mut docs = unsafe { scan(client, window, true) }
        .map_err(|e| e.to_string())?
        .elements;
    if docs.len() == 1 {
        return Ok(docs.remove(0));
    }
    if (2..=32).contains(&docs.len()) {
        // Verify ancestry, never pick the largest rectangle or first visible frame.
        let walker = unsafe { client.RawViewWalker() }.map_err(|e| e.to_string())?;
        let mut top = None;
        for doc in docs {
            let mut ancestor = doc.clone();
            let mut resolved = false;
            for _ in 0..64 {
                unsafe {
                    ancestor = walker
                        .GetParentElement(&ancestor)
                        .map_err(|e| e.to_string())?;
                    if client
                        .CompareElements(&ancestor, window)
                        .map_err(|e| e.to_string())?
                        .as_bool()
                    {
                        if top.is_some() {
                            return Err("Multiple visible pages. Focus a single page first.".into());
                        }
                        top = Some(doc);
                        resolved = true;
                        break;
                    }
                    if ancestor.CurrentControlType().map_err(|e| e.to_string())?
                        == UIA_DocumentControlTypeId
                    {
                        resolved = true;
                        break;
                    }
                }
            }
            if !resolved {
                return Err("Cannot verify page ancestry.".into());
            }
        }
        if let Some(doc) = top {
            return Ok(doc);
        }
    }
    Err("Could not isolate one visible browser document. Inspect the screen.".into())
}

fn snapshot(client: &IUIAutomation2, hwnd: isize, page: bool) -> Result<(Scope, Snapshot), String> {
    if hwnd == 0 || foreground() != hwnd {
        return Err("Foreground window changed.".into());
    }
    let mut root =
        unsafe { client.ElementFromHandle(HWND(hwnd as _)) }.map_err(|e| e.to_string())?;
    let document = if page {
        root = browser_root(client, &root)?;
        Some(document_id(&root)?)
    } else {
        None
    };
    let list = unsafe { scan(client, &root, false) }.map_err(|e| e.to_string())?;
    if foreground() != hwnd
        || (page
            && unsafe { root.CurrentIsOffscreen() }
                .map_err(|e| e.to_string())?
                .as_bool())
    {
        return Err("Window changed while reading controls.".into());
    }
    Ok((
        Scope {
            window: hwnd,
            document,
        },
        list,
    ))
}

fn scoped(client: &IUIAutomation2, scope: &Scope) -> Result<Snapshot, String> {
    let (now, snap) = snapshot(client, scope.window, scope.document.is_some())?;
    scope.check(&now)?;
    Ok(snap)
}

pub fn inspect(hwnd: isize, page: bool) -> Result<(Scope, Vec<Control>), String> {
    with_client(|client| {
        let (scope, snap) = snapshot(client, hwnd, page)?;
        Ok((scope, snap.controls))
    })
}

pub fn controls(hwnd: isize, page: bool, query: &str) -> Result<Vec<Control>, String> {
    let filter = query.trim().to_lowercase();
    Ok(inspect(hwnd, page)?
        .1
        .into_iter()
        .filter(|c| c.name.to_lowercase().contains(&filter))
        .collect())
}

fn locate(
    client: &IUIAutomation2,
    scope: &Scope,
    step: &Step,
    active: &dyn Fn() -> bool,
) -> Result<(Control, IUIAutomationElement), String> {
    until(Duration::from_millis(1750), active, || {
        let snap = scoped(client, scope)?;
        let Some(control) = unique(&snap.controls, &step.name, &step.role)? else {
            return Ok(None);
        };
        if !control.enabled {
            return Ok(None);
        }
        if let Some(name) = &step.expect {
            require_absent(&snap.controls, name)?;
        }
        let index = snap.controls.iter().position(|c| c == control).unwrap();
        Ok(Some((control.clone(), snap.elements[index].clone())))
    })
}

pub fn perform(
    hwnd: isize,
    page: bool,
    step: &Step,
    active: &dyn Fn() -> bool,
) -> Result<Effect, String> {
    let scope = if page {
        inspect(hwnd, true)?.0
    } else {
        Scope {
            window: hwnd,
            document: None,
        }
    };
    perform_scoped(&scope, step, active)
}

pub fn perform_scoped(
    scope: &Scope,
    step: &Step,
    active: &dyn Fn() -> bool,
) -> Result<Effect, String> {
    with_client(|client| {
        let hwnd = scope.window;
        let (control, element) = locate(client, scope, step, active)?;
        match step.action {
            Operation::Guide => return Ok(Effect::Guide(control)),
            Operation::Wait => return Ok(Effect::Verified),
            _ => {}
        }
        let check = || -> WinResult<()> {
            unsafe {
                if let Some(expected) = &scope.document {
                    let window = client.ElementFromHandle(HWND(hwnd as _))?;
                    let current = browser_root(client, &window).and_then(|doc| document_id(&doc));
                    if current.as_ref().ok() != Some(expected) {
                        return Err(windows::core::Error::new(
                            windows::Win32::Foundation::E_ABORT,
                            "Browser document changed",
                        ));
                    }
                }
                if !element.CurrentIsEnabled()?.as_bool()
                    || element.CurrentIsOffscreen()?.as_bool()
                    || element.CurrentIsPassword()?.as_bool()
                    || role(element.CurrentControlType()?) != control.role
                    || element.CurrentName()? != control.name
                    || foreground() != hwnd
                    || !active()
                {
                    return Err(windows::core::Error::new(
                        windows::Win32::Foundation::E_ABORT,
                        "Target changed or interrupted",
                    ));
                }
            }
            Ok(())
        };
        let mut effect =
            unsafe { act(&element, step, &check, &|| active() && foreground() == hwnd) }.map_err(
                |e| {
                    format!(
                        "Control unavailable or result uncertain. Reinspect before retrying. {e}"
                    )
                },
            )?;
        if !active() || foreground() != hwnd {
            return Err("Action sent once. Target changed or user took over. Reinspect.".into());
        }
        if step.text.is_some() && effect != Effect::Verified {
            return Ok(Effect::Dispatched);
        }
        if let Some(name) = &step.expect {
            until(Duration::from_secs(3), active, || {
                let snap = scoped(client, scope)?;
                Ok(unique(&snap.controls, name, "")?
                    .filter(|c| c.enabled)
                    .map(|_| ()))
            })
            .map_err(|e| format!("Action sent once. Expected result not verified. {e}"))?;
            effect = Effect::Verified;
        }
        Ok(effect)
    })
}

unsafe fn act(
    el: &IUIAutomationElement,
    step: &Step,
    check: &dyn Fn() -> WinResult<()>,
    active: &dyn Fn() -> bool,
) -> WinResult<Effect> {
    let verify = |probe: &dyn Fn() -> WinResult<bool>| -> WinResult<Effect> {
        let start = Instant::now();
        while active() && start.elapsed() < Duration::from_millis(650) {
            if probe()? {
                return Ok(Effect::Verified);
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        Ok(Effect::Dispatched)
    };
    if let Some(text) = &step.text {
        let input = el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)?;
        if input.CurrentIsReadOnly()?.as_bool() || el.CurrentControlType()? != UIA_EditControlTypeId
        {
            return Err(windows::core::Error::new(
                windows::Win32::Foundation::E_ACCESSDENIED,
                "Requires an editable text field",
            ));
        }
        let value = BSTR::from(text.as_str());
        check()?;
        input.SetValue(&value)?;
        return verify(&|| Ok(input.CurrentValue()? == value));
    }
    if let Ok(toggle) = el.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId) {
        let old = toggle.CurrentToggleState()?;
        check()?;
        toggle.Toggle()?;
        return verify(&|| Ok(toggle.CurrentToggleState()? != old));
    }
    if let Ok(select) =
        el.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)
    {
        check()?;
        select.Select()?;
        return verify(&|| Ok(select.CurrentIsSelected()?.as_bool()));
    }
    if let Ok(invoke) = el.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) {
        check()?;
        invoke.Invoke()?;
        return Ok(Effect::Dispatched);
    }
    let expand =
        el.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId)?;
    let old = expand.CurrentExpandCollapseState()?;
    check()?;
    if old == ExpandCollapseState_Collapsed {
        expand.Expand()?
    } else {
        expand.Collapse()?
    }
    verify(&|| Ok(expand.CurrentExpandCollapseState()? != old))
}

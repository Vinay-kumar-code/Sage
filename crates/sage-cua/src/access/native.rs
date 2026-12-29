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

fn snapshot(client: &IUIAutomation2, hwnd: isize, page: bool) -> Result<Snapshot, String> {
    if hwnd == 0 || foreground() != hwnd {
        return Err("Foreground window changed.".into());
    }
    let mut root =
        unsafe { client.ElementFromHandle(HWND(hwnd as _)) }.map_err(|e| e.to_string())?;
    if page {
        let (_, process) = sage_windows::get_active_window_summary();
        if !matches!(
            process.unwrap_or_default().to_ascii_lowercase().as_str(),
            "msedge.exe" | "chrome.exe" | "brave.exe" | "firefox.exe" | "vivaldi.exe" | "opera.exe"
        ) {
            return Err("Focus a supported browser first.".into());
        }
        // Only the active document. Exclude browser toolbar, address bar and other tabs.
        let docs = unsafe { scan(client, &root, true) }.map_err(|e| e.to_string())?;
        if docs.elements.len() != 1 {
            return Err(
                "Could not isolate one visible browser document. Inspect the screen.".into(),
            );
        }
        root = docs.elements.into_iter().next().unwrap();
    }
    let list = unsafe { scan(client, &root, false) }.map_err(|e| e.to_string())?;
    if foreground() != hwnd {
        return Err("Window changed while reading controls.".into());
    }
    Ok(list)
}

pub fn controls(hwnd: isize, page: bool, query: &str) -> Result<Vec<Control>, String> {
    let filter = query.to_lowercase();
    with_client(|client| {
        Ok(snapshot(client, hwnd, page)?
            .controls
            .into_iter()
            .filter(|c| c.name.to_lowercase().contains(&filter))
            .take(60)
            .collect())
    })
}

fn locate(
    client: &IUIAutomation2,
    hwnd: isize,
    page: bool,
    step: &Step,
    active: &dyn Fn() -> bool,
) -> Result<(Control, IUIAutomationElement), String> {
    until(Duration::from_millis(1750), active, || {
        let snap = snapshot(client, hwnd, page)?;
        let Some(control) = unique(&snap.controls, &step.name, &step.role)? else {
            return Ok(None);
        };
        if !control.enabled {
            return Ok(None);
        }
        if step.expect.as_ref().is_some_and(|name| {
            snap.controls
                .iter()
                .any(|c| c.name.eq_ignore_ascii_case(name))
        }) {
            return Err("Expected result already visible. Reinspect before acting.".into());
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
    with_client(|client| {
        let (control, element) = locate(client, hwnd, page, step, active)?;
        match step.action {
            Operation::Guide => return Ok(Effect::Guide(control)),
            Operation::Wait => return Ok(Effect::Verified),
            _ => {}
        }
        let check = || -> WinResult<()> {
            unsafe {
                if !element.CurrentIsEnabled()?.as_bool()
                    || element.CurrentIsOffscreen()?.as_bool()
                    || element.CurrentIsPassword()?.as_bool()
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
        let mut effect = unsafe { act(&element, step, &check, active) }.map_err(|e| {
            format!("Control unavailable or result uncertain. Reinspect before retrying. {e}")
        })?;
        if let Some(name) = &step.expect {
            until(Duration::from_secs(3), active, || {
                let snap = snapshot(client, hwnd, page)?;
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

#import <ApplicationServices/ApplicationServices.h>
#import <Foundation/Foundation.h>
#import <unistd.h>

typedef struct {
    int32_t pid;
    double x, y, width, height;
} AgentFocus;

bool livehub_agent_supported(void) {
    if (@available(macOS 14.0, *)) { return true; }
    return false;
}

static bool string_is(CFTypeRef value, CFStringRef expected) {
    return value && CFGetTypeID(value) == CFStringGetTypeID() && CFEqual(value, expected);
}

// Return only metadata for a settable ordinary text control. Never read its value.
static AXUIElementRef focused_field(AgentFocus *focus) {
    AXUIElementRef system = AXUIElementCreateSystemWide();
    CFTypeRef element = NULL, role = NULL, subrole = NULL, pos = NULL, size = NULL;
    AXUIElementRef result = NULL;
    Boolean settable = false;
    pid_t pid = 0;
    CGPoint p;
    CGSize s;
    if (AXUIElementCopyAttributeValue(system, kAXFocusedUIElementAttribute, &element) != kAXErrorSuccess ||
        !element || CFGetTypeID(element) != AXUIElementGetTypeID()) goto out;
    AXUIElementRef field = (AXUIElementRef)element;
    if (AXUIElementGetPid(field, &pid) != kAXErrorSuccess || pid == getpid() || pid <= 0) goto out;
    if (AXUIElementCopyAttributeValue(field, kAXRoleAttribute, &role) != kAXErrorSuccess ||
        !(string_is(role, kAXTextFieldRole) || string_is(role, kAXTextAreaRole))) goto out;
    AXUIElementCopyAttributeValue(field, kAXSubroleAttribute, &subrole);
    if (string_is(subrole, kAXSecureTextFieldSubrole)) goto out;
    if (AXUIElementIsAttributeSettable(field, kAXValueAttribute, &settable) != kAXErrorSuccess || !settable) goto out;
    if (AXUIElementCopyAttributeValue(field, kAXPositionAttribute, &pos) != kAXErrorSuccess ||
        AXUIElementCopyAttributeValue(field, kAXSizeAttribute, &size) != kAXErrorSuccess ||
        !pos || !size || CFGetTypeID(pos) != AXValueGetTypeID() || CFGetTypeID(size) != AXValueGetTypeID() ||
        !AXValueGetValue((AXValueRef)pos, kAXValueCGPointType, &p) ||
        !AXValueGetValue((AXValueRef)size, kAXValueCGSizeType, &s) ||
        s.width <= 0 || s.height <= 0) goto out;
    *focus = (AgentFocus){ pid, p.x, p.y, s.width, s.height };
    result = (AXUIElementRef)CFRetain(element);
out:
    if (element) CFRelease(element);
    if (role) CFRelease(role);
    if (subrole) CFRelease(subrole);
    if (pos) CFRelease(pos);
    if (size) CFRelease(size);
    CFRelease(system);
    return result;
}

bool livehub_agent_focus(AgentFocus *focus) {
    AXUIElementRef field = focused_field(focus);
    if (!field) return false;
    CFRelease(field);
    return true;
}

bool livehub_replace_focused_text(const char *text, const AgentFocus *expected) {
    AgentFocus now;
    AXUIElementRef field = focused_field(&now);
    if (!field) return false;
    bool same = now.pid == expected->pid && now.x == expected->x && now.y == expected->y &&
        now.width == expected->width && now.height == expected->height;
    CFStringRef value = same ? CFStringCreateWithCString(kCFAllocatorDefault, text, kCFStringEncodingUTF8) : NULL;
    bool ok = value && AXUIElementSetAttributeValue(field, kAXValueAttribute, value) == kAXErrorSuccess;
    if (value) CFRelease(value);
    CFRelease(field);
    return ok;
}

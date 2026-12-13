// Keep the Core Graphics ABI and event field constants in the Apple SDK.
#include <CoreGraphics/CoreGraphics.h>
#include <IOKit/pwr_mgt/IOPMLib.h>
#include <stdbool.h>
#include <stdint.h>
#include <time.h>

bool rkvm_post_access(bool request) {
    return CGPreflightPostEventAccess() || (request && CGRequestPostEventAccess());
}

// The shared desktop sink serializes calls. Quartz posts alone do not
// wake a sleeping display. Refresh one timed assertion, not one per packet.
static void user_activity(void) {
    static IOPMAssertionID assertion = kIOPMNullAssertionID;
    static uint64_t next;
    uint64_t now = clock_gettime_nsec_np(CLOCK_MONOTONIC_RAW);
    if (now < next) return;
    next = now + 500000000ULL;
    // The user is at the KVM's local display. A power-management failure
    // must not block input or tear down the network connection.
    IOPMAssertionDeclareUserActivity(CFSTR("rkvm keyboard and mouse"),
                                    kIOPMUserActiveLocal, &assertion);
}

static bool post(CGEventRef event, uint64_t flags, bool activity) {
    if (!event) return false;
    if (activity) user_activity();
    CGEventSetFlags(event, flags);
    CGEventPost(kCGHIDEventTap, event);
    CFRelease(event);
    return true;
}

bool rkvm_keyboard(uint16_t code, bool down, bool repeat, uint64_t flags) {
    CGEventRef event = CGEventCreateKeyboardEvent(NULL, code, down);
    if (!event) return false;
    if (code >= 54 && code <= 63) CGEventSetType(event, kCGEventFlagsChanged);
    if (repeat) CGEventSetIntegerValueField(event, kCGKeyboardEventAutorepeat, 1);
    return post(event, flags, down && !repeat);
}

bool rkvm_scroll(int32_t vertical, int32_t horizontal, uint64_t flags) {
    return post(CGEventCreateScrollWheelEvent2(NULL, kCGScrollEventUnitLine,
                                               2, vertical, horizontal, 0), flags,
                vertical != 0 || horizontal != 0);
}

static bool cursor(CGPoint *point) {
    CGEventRef snapshot = CGEventCreate(NULL);
    if (!snapshot) return false;
    *point = CGEventGetLocation(snapshot);
    CFRelease(snapshot);
    return true;
}

bool rkvm_motion(int32_t x, int32_t y, int32_t drag, uint64_t flags) {
    CGPoint p;
    if (!cursor(&p)) return false;
    p.x += x;
    p.y += y;
    CGEventType type = kCGEventMouseMoved;
    if (drag == 0) type = kCGEventLeftMouseDragged;
    else if (drag == 1) type = kCGEventRightMouseDragged;
    else if (drag >= 2) type = kCGEventOtherMouseDragged;
    CGEventRef event = CGEventCreateMouseEvent(NULL, type, p, drag < 0 ? 0 : drag);
    if (!event) return false;
    CGEventSetIntegerValueField(event, kCGMouseEventDeltaX, x);
    CGEventSetIntegerValueField(event, kCGMouseEventDeltaY, y);
    return post(event, flags, x != 0 || y != 0);
}

bool rkvm_button(uint8_t button, bool down, uint64_t flags) {
    CGPoint p;
    if (!cursor(&p)) return false;
    CGEventType type;
    if (button == 0) type = down ? kCGEventLeftMouseDown : kCGEventLeftMouseUp;
    else if (button == 1) type = down ? kCGEventRightMouseDown : kCGEventRightMouseUp;
    else type = down ? kCGEventOtherMouseDown : kCGEventOtherMouseUp;
    CGEventRef event = CGEventCreateMouseEvent(NULL, type, p, button);
    if (!event) return false;

    // Calls are serialized by the shared desktop sink. Reuse the down count
    // on the matching up so applications recognize double/triple clicks.
    static CGPoint last;
    static uint64_t last_down;
    static int last_button = -1;
    static int clicks[5];
    if (button < 5) {
        if (down) {
            uint64_t now = CGEventGetTimestamp(event);
            double dx = p.x - last.x, dy = p.y - last.y;
            bool multiple = last_button == button && now - last_down < 500000000ULL
                            && dx * dx + dy * dy <= 16;
            clicks[button] = multiple && clicks[button] < 3 ? clicks[button] + 1 : 1;
            last_button = button;
            last_down = now;
            last = p;
        }
        CGEventSetIntegerValueField(event, kCGMouseEventClickState, clicks[button]);
    }
    return post(event, flags, down);
}

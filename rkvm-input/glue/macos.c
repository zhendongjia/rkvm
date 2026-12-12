// Keep the Core Graphics ABI and event field constants in the Apple SDK.
#include <CoreGraphics/CoreGraphics.h>
#include <stdbool.h>
#include <stdint.h>

bool rkvm_post_access(bool request) {
    return CGPreflightPostEventAccess() || (request && CGRequestPostEventAccess());
}

static bool post(CGEventRef event, uint64_t flags) {
    if (!event) return false;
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
    return post(event, flags);
}

bool rkvm_scroll(int32_t vertical, int32_t horizontal, uint64_t flags) {
    return post(CGEventCreateScrollWheelEvent2(NULL, kCGScrollEventUnitLine,
                                               2, vertical, horizontal, 0), flags);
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
    return post(event, flags);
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
    return post(event, flags);
}

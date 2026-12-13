// Keep the Core Graphics ABI and event field constants in the Apple SDK.
#include <CoreGraphics/CoreGraphics.h>
#include <IOKit/pwr_mgt/IOPMLib.h>
#include <math.h>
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

// Quartz accepts arbitrary global coordinates. WindowServer can draw the
// pointer at an edge while CGEventGetLocation still returns the off-screen
// position, including on subsequent scroll events. Work in display points.
enum { max_displays = 32 };
typedef struct {
    CGRect bounds[max_displays];
    uint32_t count;
} DisplayLayout;

static void active_layout(DisplayLayout *layout) {
    CGDirectDisplayID ids[max_displays];
    uint32_t count = 0;
    layout->count = 0;
    if (CGGetActiveDisplayList(max_displays, ids, &count) == kCGErrorSuccess) {
        for (uint32_t i = 0; i < count; ++i) {
            CGRect bounds = CGDisplayBounds(ids[i]);
            if (!CGRectIsEmpty(bounds)) layout->bounds[layout->count++] = bounds;
        }
    }
    if (!layout->count) {
        CGRect main = CGDisplayBounds(CGMainDisplayID());
        if (!CGRectIsEmpty(main)) layout->bounds[layout->count++] = main;
    }
}

static CGPoint on_screen(const DisplayLayout *layout, CGPoint p) {
    // While the display system is unavailable, preserve Quartz's own
    // location rather than redirecting an unrelated click to the origin.
    CGPoint nearest = p;
    double best = INFINITY;
    for (uint32_t i = 0; i < layout->count; ++i) {
        CGRect r = layout->bounds[i];
        if (CGRectContainsPoint(r, p)) return p;
        CGPoint q = CGPointMake(fmax(CGRectGetMinX(r), fmin(p.x, CGRectGetMaxX(r) - 1)),
                                fmax(CGRectGetMinY(r), fmin(p.y, CGRectGetMaxY(r) - 1)));
        double dx = p.x - q.x, dy = p.y - q.y;
        double distance = dx * dx + dy * dy;
        if (distance < best) {
            nearest = q;
            best = distance;
        }
    }
    return nearest;
}

bool rkvm_scroll(int32_t vertical, int32_t horizontal, uint64_t flags) {
    CGEventRef event = CGEventCreateScrollWheelEvent2(NULL, kCGScrollEventUnitLine,
                                                     2, vertical, horizontal, 0);
    if (!event) return false;
    DisplayLayout layout;
    active_layout(&layout);
    CGEventSetLocation(event, on_screen(&layout, CGEventGetLocation(event)));
    return post(event, flags, vertical != 0 || horizontal != 0);
}

static bool cursor(DisplayLayout *layout, CGPoint *point) {
    CGEventRef snapshot = CGEventCreate(NULL);
    if (!snapshot) return false;
    active_layout(layout);
    *point = on_screen(layout, CGEventGetLocation(snapshot));
    CFRelease(snapshot);
    return true;
}

bool rkvm_motion(int32_t x, int32_t y, int32_t drag, uint64_t flags) {
    DisplayLayout layout;
    CGPoint start;
    if (!cursor(&layout, &start)) return false;
    // Repair a stale origin first so even a one-point move back works.
    CGPoint p = on_screen(&layout, CGPointMake(start.x + x, start.y + y));
    CGEventType type = kCGEventMouseMoved;
    if (drag == 0) type = kCGEventLeftMouseDragged;
    else if (drag == 1) type = kCGEventRightMouseDragged;
    else if (drag >= 2) type = kCGEventOtherMouseDragged;
    CGEventRef event = CGEventCreateMouseEvent(NULL, type, p, drag < 0 ? 0 : drag);
    if (!event) return false;
    CGEventSetIntegerValueField(event, kCGMouseEventDeltaX, llround(p.x - start.x));
    CGEventSetIntegerValueField(event, kCGMouseEventDeltaY, llround(p.y - start.y));
    return post(event, flags, x != 0 || y != 0);
}

bool rkvm_button(uint8_t button, bool down, uint64_t flags) {
    DisplayLayout layout;
    CGPoint p;
    if (!cursor(&layout, &p)) return false;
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

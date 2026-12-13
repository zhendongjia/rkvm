// Exercise the Quartz adapter without posting anything to the desktop.
#include <CoreGraphics/CoreGraphics.h>
#include <IOKit/pwr_mgt/IOPMLib.h>
#include <assert.h>
#include <time.h>

static unsigned reports, posts;
static CGRect screens[3];
static uint32_t screen_count;
static CGPoint pointer, delivered;
static int64_t delta_x, delta_y;
static CGError test_displays(uint32_t limit, CGDirectDisplayID *ids, uint32_t *count) {
    assert(limit >= screen_count);
    for (uint32_t i = 0; i < screen_count; ++i) ids[i] = i + 1;
    *count = screen_count;
    return kCGErrorSuccess;
}
static CGRect test_bounds(CGDirectDisplayID id) {
    assert(id >= 1 && id <= screen_count);
    return screens[id - 1];
}
static CGEventRef test_cursor(CGEventSourceRef source) {
    CGEventRef e = CGEventCreate(source);
    assert(e);
    CGEventSetLocation(e, pointer);
    return e;
}
static CGEventRef test_wheel(CGEventSourceRef source, CGScrollEventUnit unit, uint32_t n,
                             int32_t v, int32_t h, int32_t z) {
    CGEventRef e = CGEventCreateScrollWheelEvent2(source, unit, n, v, h, z);
    assert(e);
    CGEventSetLocation(e, pointer);
    return e;
}
static uint64_t now;
static uint64_t test_clock(clockid_t clock) {
    (void)clock;
    return now;
}
static IOReturn test_activity(CFStringRef name, IOPMUserActiveType type,
                              IOPMAssertionID *id) {
    assert(name && type == kIOPMUserActiveLocal);
    assert(*id == reports);
    *id = ++reports;
    return reports == 4 ? kIOReturnError : kIOReturnSuccess;
}
static void test_post(CGEventTapLocation tap, CGEventRef event) {
    assert(tap == kCGHIDEventTap && event);
    delivered = CGEventGetLocation(event);
    if (CGEventGetType(event) == kCGEventMouseMoved) {
        delta_x = CGEventGetIntegerValueField(event, kCGMouseEventDeltaX);
        delta_y = CGEventGetIntegerValueField(event, kCGMouseEventDeltaY);
    }
    ++posts;
}
#define CGGetActiveDisplayList test_displays
#define CGDisplayBounds test_bounds
#define CGEventCreate test_cursor
#define CGEventCreateScrollWheelEvent2 test_wheel
#define CGEventPost test_post
#define IOPMAssertionDeclareUserActivity test_activity
#define clock_gettime_nsec_np test_clock
#include "../../rkvm-input/glue/macos.c"

int main(void) {
    screen_count = 1;
    screens[0] = CGRectMake(0, 0, 1440, 900);
    pointer = CGPointMake(450, 325);
    assert(rkvm_motion(1, 0, -1, 0));
    assert(reports == 1);
    now += 1000000;
    assert(rkvm_motion(0, 1, -1, 0));
    assert(reports == 1);
    now += 2000000000;
    assert(rkvm_keyboard(0, false, false, 0));
    assert(rkvm_keyboard(0, true, true, 0));
    assert(rkvm_button(0, false, 0));
    assert(reports == 1);
    assert(rkvm_keyboard(0, true, false, 0));
    assert(reports == 2);
    now += 2000000000;
    assert(rkvm_scroll(0, 1, 0));
    assert(reports == 3);
    now += 2000000000;
    assert(rkvm_button(0, true, 0));
    assert(reports == 4 && posts == 8);

    // A large excursion must not create a hidden distance to travel back.
    assert(rkvm_motion(0, -1800, -1, 0));
    assert(delivered.x == 450 && delivered.y == 0 && delta_y == -325);
    pointer = delivered;
    assert(rkvm_motion(25, 80, -1, 0));
    assert(delivered.x == 475 && delivered.y == 80);
    assert(delta_x == 25 && delta_y == 80);
    pointer = CGPointMake(-390, -1643);
    assert(rkvm_scroll(1, 0, 0));
    assert(delivered.x == 0 && delivered.y == 0);
    assert(rkvm_button(0, false, 0));
    assert(delivered.x == 0 && delivered.y == 0);
    assert(rkvm_motion(1, 2, -1, 0));
    assert(delivered.x == 1 && delivered.y == 2);
    pointer = CGPointMake(1430, 890);
    assert(rkvm_motion(50, 70, 0, 0));
    assert(delivered.x == 1439 && delivered.y == 899);
    assert(rkvm_motion(10, 10, -1, 0));
    assert(delivered.x == 1439 && delivered.y == 899);
    pointer = delivered;
    assert(rkvm_motion(-1, -1, -1, 0));
    assert(delivered.x == 1438 && delivered.y == 898);

    // Active displays can have negative origins or gaps in their union.
    screens[1] = CGRectMake(-800, -100, 800, 600);
    screen_count = 2;
    pointer = CGPointMake(2, 310);
    assert(rkvm_motion(-20, -5, -1, 0));
    assert(delivered.x == -18 && delivered.y == 305);
    pointer = CGPointMake(-550, 450);
    assert(rkvm_motion(0, 200, -1, 0));
    assert(delivered.x == -550 && delivered.y == 499);
    screen_count = 1;
    pointer = delivered;
    assert(rkvm_motion(12, 1, -1, 0));
    assert(delivered.x == 12 && delivered.y == 500);
    return 0;
}

#import <AppKit/AppKit.h>
#import <QuartzCore/QuartzCore.h>
#include <math.h>
#include <dlfcn.h>

enum { MiniPrevious=1, MiniToggle=2, MiniNext=4, MiniFavorite=8, MiniQueue=16, MiniFloatingLyrics=32 };
static NSPanel *mini;
static __weak NSWindow *mainWindow;
static BOOL mainHiddenForMini;
static id activationObserver;
static NSTextField *titleField, *subField;
static NSImageView *cover;
static NSSlider *timeline, *volume;
static NSButton *play, *heart, *words, *coverHit, *previous, *next, *volumeButton;
static NSTextField *volumePercent;
static NSPopover *volumePopover;
static NSView *strip, *queuePane, *queueLine;
static NSScrollView *queueScroll;
static NSTableView *queueTable;
static NSButton *queueButton;
static NSTextField *queueCount, *queueEmpty, *queueHeading;
static NSMutableArray<NSArray<NSString *> *> *queueTracks;
static BOOL queueExpanded;
static CGFloat queueVerticalShift;
static void setQueueExpanded(BOOL expanded);
static unsigned commands;
static NSInteger queuedIndex = -1;
static double pendingSeek = -1., pendingVolume = -1.;
static BOOL lyricsVisible = YES;
static BOOL lightTheme;
static BOOL draggingTimeline, draggingVolume;
static NSInteger activeQueueIndex = -1;

static void closeMini(void) {
    if (!mini.isVisible) return;
    [volumePopover close];
    setQueueExpanded(NO);
    [mini saveFrameUsingName:@"BiliMusicMiniPlayer"];
    [mini orderOut:nil];
    commands = 0;
    pendingSeek = pendingVolume = -1.;
    queuedIndex = -1;
    draggingTimeline = draggingVolume = NO;
}
static void restoreMain(BOOL activate) {
    NSWindow *window=mainWindow;
    if (!window || !mainHiddenForMini) return;
    closeMini();
    mainHiddenForMini=NO;
    if (activate && !getenv("BM_ISOLATED_FIXTURE")) [NSApp activateIgnoringOtherApps:YES];
    [window makeKeyAndOrderFront:nil];
}

extern void bm_install_music_status(void (*showWindow)(void));
extern int bm_music_status_fixture(int action);
void bm_mini_toggle(void);

static void showCurrentPresentation(void) {
    NSWindow *window=mainWindow;
    if (!window) return;
    if (mainHiddenForMini) {
        [window orderOut:nil];
        [mini orderFrontRegardless];
    } else {
        closeMini();
        if (!getenv("BM_ISOLATED_FIXTURE")) [NSApp activateIgnoringOtherApps:YES];
        if (window.isMiniaturized) [window deminiaturize:nil];
        [window makeKeyAndOrderFront:nil];
    }
}

void bm_mini_register_main(void *view) {
    if (!view) return;
    mainWindow=[(__bridge NSView *)view window];
    if (@available(macOS 11.0, *)) mainWindow.titlebarSeparatorStyle=NSTitlebarSeparatorStyleNone;
    bm_install_music_status(showCurrentPresentation);
    if (!activationObserver) {
        activationObserver=[NSNotificationCenter.defaultCenter addObserverForName:NSApplicationDidBecomeActiveNotification
              object:NSApp queue:NSOperationQueue.mainQueue usingBlock:^(NSNotification *note) {
            (void)note;
            if (mainHiddenForMini && !mini.isVisible) [mini orderFrontRegardless];
        }];
    }
}
void bm_main_titlebar_drag(void *view) {
    NSWindow *window=[(__bridge NSView *)view window];
    NSEvent *event=NSApp.currentEvent;
    if (!window || window!=mainWindow || event.window!=window || event.type!=NSEventTypeLeftMouseDown
        || (window.styleMask & NSWindowStyleMaskFullScreen)) return;
    if (event.clickCount==2) {
        NSString *action=[NSUserDefaults.standardUserDefaults stringForKey:@"AppleActionOnDoubleClick"];
        if ([action isEqualToString:@"Minimize"]) [window miniaturize:nil];
        else if (!action || [action isEqualToString:@"Maximize"] || [action isEqualToString:@"Zoom"])
            [window zoom:nil];
        return;
    }
    [window performWindowDragWithEvent:event];
}

void bm_immersive_fixture_window(void *view);
void bm_main_titlebar_fixture(void *view) {
    if (!getenv("BM_ISOLATED_FIXTURE") || !view) return;
    NSView *native=(__bridge NSView *)view;
    NSWindow *window=native.window;
    BOOL buttons=YES;
    for (NSNumber *type in @[@(NSWindowCloseButton),@(NSWindowMiniaturizeButton),@(NSWindowZoomButton)]) {
        NSButton *button=[window standardWindowButton:type.unsignedIntegerValue];
        NSRect rect=[native convertRect:button.bounds fromView:button];
        double top=native.isFlipped ? NSMinY(rect) : NSHeight(native.bounds)-NSMaxY(rect);
        buttons=buttons && button && !button.hidden && button.enabled
          && NSMaxX(rect)<78 && top>=0 && top+NSHeight(rect)<=30;
    }
    BOOL transparent=window.titlebarAppearsTransparent && window.titleVisibility==NSWindowTitleHidden
        && (window.styleMask & NSWindowStyleMaskFullSizeContentView)
        && fabs(NSHeight(native.bounds)-NSHeight(window.frame))<1;
    BOOL separator=YES;
    if (@available(macOS 11.0, *)) separator=window.titlebarSeparatorStyle==NSTitlebarSeparatorStyleNone;
    fprintf(stderr,"fixture titlebar: transparent=%d traffic=%d separator_hidden=%d\n",transparent,buttons,separator);
    bm_immersive_fixture_window(view);
}

void bm_immersive_fixture_window(void *view) {
    if (!view || !getenv("BM_ISOLATED_FIXTURE")) return;
    NSWindow *window=[(__bridge NSView *)view window];
    fprintf(stderr,"fixture immersive window id=%ld\n",(long)window.windowNumber);
    const char *requested=getenv("BM_IMMERSIVE_PNG");
    NSString *path=requested ? [NSString stringWithUTF8String:requested] : nil;
    if (!path.length || window.windowNumber<=0) return;
    CGWindowID identifier=(CGWindowID)window.windowNumber;
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW,350 * NSEC_PER_MSEC),dispatch_get_main_queue(), ^{
        // Own application and exact fixture window only. No screen capture prompt.
        typedef CGImageRef (*WindowImage)(CGRect, CGWindowListOption, CGWindowID, CGWindowImageOption);
        WindowImage capture=(WindowImage)dlsym(RTLD_DEFAULT,"CGWindowListCreateImage");
        if (!capture) { fprintf(stderr,"fixture immersive capture unavailable\n"); return; }
        CGImageRef image=capture(CGRectNull,kCGWindowListOptionIncludingWindow,identifier,kCGWindowImageBoundsIgnoreFraming);
        if (!image) { fprintf(stderr,"fixture immersive capture unavailable\n"); return; }
        NSBitmapImageRep *bitmap=[[NSBitmapImageRep alloc] initWithCGImage:image];
        CGImageRelease(image);
        BOOL written=[[bitmap representationUsingType:NSBitmapImageFileTypePNG properties:@{}] writeToFile:path atomically:YES];
        fprintf(stderr,"fixture immersive capture %s\n",written ? "saved" : "unavailable");
    });
}
int bm_system_icons_fixture(void) {
    if (!getenv("BM_ISOLATED_FIXTURE") || !mainWindow) return 0;
    NSString *iconName=[NSBundle.mainBundle objectForInfoDictionaryKey:@"CFBundleIconFile"];
    NSURL *resource=[NSBundle.mainBundle URLForResource:iconName.stringByDeletingPathExtension withExtension:@"icns"];
    NSImage *appIcon=resource ? [[NSImage alloc] initWithContentsOfURL:resource] : nil;
    if (!appIcon || !bm_music_status_fixture(0)) return 0;
    [mainWindow orderOut:nil];
    if (!bm_music_status_fixture(1) || !mainWindow.isVisible || mini.isVisible) return 0;
    bm_mini_toggle();
    if (mainWindow.isVisible || !mini.isVisible) return 0;
    closeMini();
    if (mainWindow.isVisible || mini.isVisible) return 0;
    if (!bm_music_status_fixture(1) || mainWindow.isVisible || !mini.isVisible) return 0;
    restoreMain(NO);
    if (!mainWindow.isVisible || mini.isVisible) return 0;
    fprintf(stderr,"fixture system icons: icns_decoded=true status_template=true menu_main_only=true menu_mini_only=true\n");
    return 1;
}

void bm_mini_reopen_main(void) {
    showCurrentPresentation();
}

static NSColor *ink(unsigned rgb) {
    return [NSColor colorWithSRGBRed:((rgb>>16)&255)/255. green:((rgb>>8)&255)/255. blue:(rgb&255)/255. alpha:1.];
}
static NSString *string(const char *chars) {
    return chars ? ([NSString stringWithUTF8String:chars] ?: @"") : @"";
}
static void setSymbol(NSButton *button, NSString *symbol, NSString *name) {
    if ([button.accessibilityLabel isEqualToString:name]) return;
    NSImage *image = [NSImage imageWithSystemSymbolName:symbol accessibilityDescription:name];
    CGFloat size = button.tag == MiniToggle ? 17. : NSWidth(button.frame) <= 16. ? 10.5 : 14.;
    button.image = [image imageWithSymbolConfiguration:[NSImageSymbolConfiguration configurationWithPointSize:size weight:NSFontWeightMedium]];
    button.accessibilityLabel = button.toolTip = name;
}

@interface BMMiniQueueRow : NSTableRowView
@property(nonatomic) BOOL currentTrack;
@property(nonatomic) BOOL hovered;
@property(nonatomic, strong) NSTrackingArea *rowTracking;
@end
@implementation BMMiniQueueRow
- (void)updateTrackingAreas {
    if (self.rowTracking) [self removeTrackingArea:self.rowTracking];
    self.rowTracking=[[NSTrackingArea alloc] initWithRect:NSZeroRect
        options:NSTrackingMouseEnteredAndExited|NSTrackingInVisibleRect|NSTrackingActiveAlways
        owner:self userInfo:nil];
    [self addTrackingArea:self.rowTracking];
    [super updateTrackingAreas];
}
- (void)mouseEntered:(NSEvent *)event { (void)event; self.hovered=YES; self.needsDisplay=YES; }
- (void)mouseExited:(NSEvent *)event { (void)event; self.hovered=NO; self.needsDisplay=YES; }
- (NSBezierPath *)rowShape {
    return [NSBezierPath bezierPathWithRoundedRect:NSInsetRect(self.bounds,2.,1.) xRadius:9. yRadius:9.];
}
- (void)drawBackgroundInRect:(NSRect)dirtyRect {
    (void)dirtyRect;
    if (!self.currentTrack && !self.hovered) return;
    NSColor *color=self.currentTrack ? ink(lightTheme ? 0x087d91 : 0x56d5e7) : ink(lightTheme ? 0x557184 : 0xc4d1dd);
    [[color colorWithAlphaComponent:self.currentTrack ? (self.hovered ? .16 : .09) : .11] setFill];
    [[self rowShape] fill];
}
- (void)drawSelectionInRect:(NSRect)dirtyRect {
    (void)dirtyRect;
    // A focused selection is distinct from the track that is actually playing.
    if (!queueTable.window.isKeyWindow || queueTable.window.firstResponder!=queueTable) return;
    [[ink(lightTheme ? 0x087d91 : 0x56d5e7) colorWithAlphaComponent:.6] setStroke];
    NSBezierPath *outline=[self rowShape];
    outline.lineWidth=1.;
    [outline stroke];
}
@end

@interface BMMiniQueueCell : NSTableCellView
@property(nonatomic) CGFloat leadingPad;
@property(nonatomic) CGFloat trailingPad;
@end
@implementation BMMiniQueueCell
- (void)layout {
    [super layout];
    NSTextField *field=self.textField;
    self.textField.frame=NSMakeRect(self.leadingPad,floor((NSHeight(self.bounds)-NSHeight(field.frame))/2.),
                                  MAX(0., NSWidth(self.bounds)-self.leadingPad-self.trailingPad),NSHeight(field.frame));
}
@end

@interface BMMiniQueueTable : NSTableView
@end
@implementation BMMiniQueueTable
- (void)keyDown:(NSEvent *)event {
    NSString *chars=event.charactersIgnoringModifiers;
    if (([chars isEqualToString:@"\r"] || [chars isEqualToString:@" "]) && self.selectedRow>=0) {
        queuedIndex=self.selectedRow;
        return;
    }
    [super keyDown:event];
}
@end

@interface BMAudioMiniActions : NSObject <NSTableViewDataSource, NSTableViewDelegate>
- (void)dispatch:(NSButton *)sender;
- (void)close:(id)sender;
- (void)restore:(id)sender;
- (void)seek:(NSSlider *)sender;
- (void)volume:(NSSlider *)sender;
- (void)choose:(NSTableView *)sender;
- (void)words:(id)sender;
- (void)showVolume:(NSButton *)sender;
@end
@implementation BMAudioMiniActions
- (void)dispatch:(NSButton *)sender {
    if (sender.tag == MiniQueue) {
        [volumePopover close];
        setQueueExpanded(!queueExpanded);
        return;
    }
    commands = (unsigned)sender.tag; // Queue no repeated playback intent if clicks arrive during one tick.
}
- (void)close:(id)sender { (void)sender; closeMini(); }
- (void)restore:(id)sender { (void)sender; restoreMain(YES); }
- (void)seek:(NSSlider *)sender { pendingSeek = sender.doubleValue; }
- (void)volume:(NSSlider *)sender { pendingVolume = sender.doubleValue; }
- (void)choose:(NSTableView *)sender {
    if (sender.clickedRow >= 0 && sender.clickedRow < (NSInteger)queueTracks.count) queuedIndex = sender.clickedRow;
}
- (NSInteger)numberOfRowsInTableView:(NSTableView *)table { (void)table; return queueTracks.count; }
- (NSView *)tableView:(NSTableView *)table viewForTableColumn:(NSTableColumn *)column row:(NSInteger)row {
    (void)table;
    NSArray<NSString *> *item=queueTracks[row];
    BOOL active=row==activeQueueIndex;
    BOOL title=[column.identifier isEqualToString:@"title"];
    BOOL number=[column.identifier isEqualToString:@"number"];
    NSString *value=title ? item[0] : number ? [NSString stringWithFormat:@"%ld",(long)row+1] : item[1];
    NSTextField *label=[NSTextField labelWithString:value];
    label.font=title ? [NSFont systemFontOfSize:12. weight:active ? NSFontWeightSemibold : NSFontWeightMedium]
        : [NSFont monospacedDigitSystemFontOfSize:10. weight:NSFontWeightRegular];
    label.lineBreakMode=NSLineBreakByTruncatingTail;
    [label sizeToFit];
    label.alignment=title ? NSTextAlignmentLeft : number ? NSTextAlignmentCenter : NSTextAlignmentRight;
    label.textColor=ink(active ? (lightTheme ? 0x087d91 : 0x61d9e8) : title ?
                        (lightTheme ? 0x152938 : 0xe9f3f8) : (lightTheme ? 0x536b7d : 0x9fadc0));
    if (title) {
        label.toolTip=value;
        if (active) label.accessibilityLabel=[NSString stringWithFormat:@"正在播放：%@", value];
    }
    BMMiniQueueCell *cell=[BMMiniQueueCell new];
    cell.leadingPad=title ? 4. : number ? 6. : 4.;
    cell.trailingPad=title ? 6. : number ? 0. : 12.;
    [cell addSubview:label];
    cell.textField=label;
    return cell;
}
- (NSTableRowView *)tableView:(NSTableView *)table rowViewForRow:(NSInteger)row {
    (void)table;
    BMMiniQueueRow *view=[BMMiniQueueRow new];
    view.currentTrack=row==activeQueueIndex;
    return view;
}


- (void)showVolume:(NSButton *)sender {
    if (volumePopover.isShown) {
        [volumePopover close];
    } else {
        [volumePopover showRelativeToRect:sender.bounds ofView:sender preferredEdge:NSMinYEdge];
    }
}
- (void)words:(id)sender {
    (void)sender;
    lyricsVisible = !lyricsVisible;
    coverHit.toolTip = lyricsVisible ? @"隐藏小窗内歌词" : @"显示小窗内歌词";
}
@end

@interface BMAudioMiniButton : NSButton
@property(nonatomic, strong) NSTrackingArea *controlTracking;
@end
@implementation BMAudioMiniButton
- (void)updateTrackingAreas {
    if (self.controlTracking) [self removeTrackingArea:self.controlTracking];
    self.controlTracking = [[NSTrackingArea alloc] initWithRect:NSZeroRect
        options:NSTrackingMouseEnteredAndExited|NSTrackingInVisibleRect|NSTrackingActiveAlways
        owner:self userInfo:nil];
    [self addTrackingArea:self.controlTracking];
    [super updateTrackingAreas];
}
- (void)mouseEntered:(NSEvent *)event {
    (void)event;
    if (self.enabled) self.layer.backgroundColor =
        [ink(lightTheme ? 0x5d778d : 0xe3edf4) colorWithAlphaComponent:.12].CGColor;
}
- (void)mouseExited:(NSEvent *)event {
    (void)event;
    self.layer.backgroundColor = NSColor.clearColor.CGColor;
}
@end

static NSRect miniSliderRange(NSView *view) {
    return NSInsetRect(view.bounds,5.,0.);
}
static BOOL miniSliderRTL(NSView *view) {
    return view.userInterfaceLayoutDirection == NSUserInterfaceLayoutDirectionRightToLeft;
}

@interface BMAudioMiniSliderCell : NSSliderCell
@property(nonatomic) BOOL pointerInside;
@property(nonatomic) BOOL dragging;
@property(nonatomic) NSRect fixtureTrack;
@property(nonatomic) NSPoint fixtureEndpoint;
@property(nonatomic) CGFloat fixtureFillEnd;
@property(nonatomic) CGFloat fixtureDotSize;
@property(nonatomic) CGFloat fixturePaintedFill;
@end
@implementation BMAudioMiniSliderCell
- (void)drawBarInside:(NSRect)rect flipped:(BOOL)flipped {
    (void)flipped;
    // Keep AppKit keyboard and accessibility behavior, while sharing the exact
    // same bounds and direction for the visible rail and pointer tracking.
    const NSRect range = miniSliderRange(self.controlView);
    CGFloat midpoint = NSMidY(rect);
    NSRect line = NSMakeRect(NSMinX(range), midpoint - 1., NSWidth(range), 2.);
    BOOL rtl = miniSliderRTL(self.controlView);
    CGFloat origin = rtl ? NSMaxX(line) : NSMinX(line);
    CGFloat value = MIN(1., MAX(0., self.doubleValue));
    CGFloat endpoint = origin + (rtl ? -1. : 1.) * NSWidth(line) * value;
    NSRect filled = NSMakeRect(MIN(origin, endpoint), NSMinY(line), fabs(endpoint - origin), 2.);
    NSColor *base = ink(lightTheme ? 0xd5e0e8 : 0x3b4f61);
    NSColor *accent = ink(lightTheme ? 0x00859b : 0x64dbe9);
    [base setFill];
    [[NSBezierPath bezierPathWithRoundedRect:line xRadius:1 yRadius:1] fill];
    if (value > 0. && NSWidth(filled) > 0.) {
        [accent setFill];
        [[NSBezierPath bezierPathWithRoundedRect:filled xRadius:1 yRadius:1] fill];
    }

    BOOL focused = self.controlView.window.isKeyWindow
        && self.controlView.window.firstResponder == self.controlView;
    BOOL interactive = self.isEnabled && (self.pointerInside || self.dragging || self.highlighted || focused);
    CGFloat side = interactive ? 7. : 4.;
    NSRect dot = NSMakeRect(endpoint - side / 2., midpoint - side / 2., side, side);
    if (interactive) {
        [[accent colorWithAlphaComponent:.22] setFill];
        [[NSBezierPath bezierPathWithOvalInRect:NSInsetRect(dot,-2.,-2.)] fill];
    }
    if (interactive || value > 0.) {
        [[accent colorWithAlphaComponent:interactive ? 1. : .78] setFill];
        [[NSBezierPath bezierPathWithOvalInRect:dot] fill];
    }
    if (getenv("BM_ISOLATED_FIXTURE")) {
        self.fixtureTrack=line;
        self.fixtureEndpoint=NSMakePoint(NSMidX(dot),NSMidY(dot));
        self.fixtureFillEnd=rtl ? NSMinX(filled) : NSMaxX(filled);
        self.fixtureDotSize=side;
        self.fixturePaintedFill=NSWidth(filled);
    }
}
- (void)drawKnob:(NSRect)knob { (void)knob; /* Already painted with the bar. */ }
@end

@interface BMAudioMiniSlider : NSSlider
@property(nonatomic) BOOL volumeSlider;
@property(nonatomic, strong) NSTrackingArea *sliderTracking;
@end
@implementation BMAudioMiniSlider
- (void)updateTrackingAreas {
    if (self.sliderTracking) [self removeTrackingArea:self.sliderTracking];
    self.sliderTracking=[[NSTrackingArea alloc] initWithRect:NSZeroRect
        options:NSTrackingMouseEnteredAndExited|NSTrackingInVisibleRect|NSTrackingActiveAlways
        owner:self userInfo:nil];
    [self addTrackingArea:self.sliderTracking];
    [super updateTrackingAreas];
}
- (void)mouseEntered:(NSEvent *)event {
    (void)event;
    ((BMAudioMiniSliderCell *)self.cell).pointerInside=YES;
    self.needsDisplay=YES;
}
- (void)mouseExited:(NSEvent *)event {
    (void)event;
    ((BMAudioMiniSliderCell *)self.cell).pointerInside=NO;
    self.needsDisplay=YES;
}
- (void)trackSliderEvent:(NSEvent *)event {
    CGFloat x=[self convertPoint:event.locationInWindow fromView:nil].x;
    NSRect range=miniSliderRange(self);
    if (NSWidth(range)<=0.) return;
    double value=MIN(1.,MAX(0.,(x-NSMinX(range))/NSWidth(range)));
    self.doubleValue=miniSliderRTL(self) ? 1.-value : value;
    [self sendAction:self.action to:self.target];
    self.needsDisplay=YES;
}
- (void)mouseDown:(NSEvent *)event {
    if (!self.enabled) return;
    [self.window makeFirstResponder:self];
    ((BMAudioMiniSliderCell *)self.cell).dragging=YES;
    if (self.volumeSlider) draggingVolume=YES; else draggingTimeline=YES;
    [self trackSliderEvent:event];
}
- (void)mouseDragged:(NSEvent *)event {
    if (((BMAudioMiniSliderCell *)self.cell).dragging) [self trackSliderEvent:event];
}
- (void)mouseUp:(NSEvent *)event {
    if (!((BMAudioMiniSliderCell *)self.cell).dragging) return;
    [self trackSliderEvent:event];
    ((BMAudioMiniSliderCell *)self.cell).dragging=NO;
    if (self.volumeSlider) draggingVolume=NO; else draggingTimeline=NO;
    self.needsDisplay=YES;
}
@end

static BMAudioMiniActions *actions;
static NSButton *iconButton(NSView *view, CGFloat x, CGFloat y, CGFloat width, NSString *symbol,
                            NSString *description, SEL selector, NSInteger tag) {
    NSButton *button = [[BMAudioMiniButton alloc] initWithFrame:NSMakeRect(x,y,width,28.)];
    button.target = actions;
    button.action = selector;
    button.wantsLayer = YES;
    button.layer.cornerRadius = 7.;
    button.title = @"";
    button.bordered = NO;
    button.imagePosition = NSImageOnly;
    [button setButtonType:NSButtonTypeMomentaryChange];
    button.tag = tag;
    button.frame = NSMakeRect(x,y,width,28.);
    button.contentTintColor = ink(0x648092);
    setSymbol(button, symbol, description);
    [view addSubview:button];
    return button;
}
static BMAudioMiniSlider *slider(NSView *view, NSRect frame, BOOL isVolume) {
    BMAudioMiniSlider *s = [[BMAudioMiniSlider alloc] initWithFrame:frame];
    s.cell = [[BMAudioMiniSliderCell alloc] init];
    s.minValue = 0.; s.maxValue = 1.; s.doubleValue = 0.;
    [s setContinuous:YES];
    s.volumeSlider = isVolume;
    s.target = actions;
    s.action = isVolume ? @selector(volume:) : @selector(seek:);
    s.accessibilityLabel = isVolume ? @"音量" : @"播放进度";
    [view addSubview:s];
    return s;
}

static void setQueueExpanded(BOOL expanded) {
    if (!mini || expanded==queueExpanded) return;
    queueExpanded=expanded;
    NSRect frame=mini.frame;
    if (expanded) {
        NSRect screen=(mini.screen ?: NSScreen.mainScreen).visibleFrame;
        CGFloat origin=MAX(NSMinY(screen), NSMaxY(frame)-304.);
        origin=MIN(origin, MAX(NSMinY(screen), NSMaxY(screen)-304.));
        queueVerticalShift=NSMinY(frame)-origin;
        frame.origin.y=origin;
        frame.size.height=304.;
    } else {
        frame.origin.y+=queueVerticalShift;
        frame.size.height=72.;
    }
    [mini setFrame:frame display:YES];
    strip.frame=NSMakeRect(0.,expanded ? 232. : 0.,480.,72.);
    queuePane.hidden=!expanded;
    setSymbol(queueButton, @"list.bullet", expanded ? @"收起播放队列" : @"播放队列");
    if (expanded && activeQueueIndex>=0) [queueTable scrollRowToVisible:activeQueueIndex];
    [mini invalidateShadow];
}

void bm_mini_toggle(void) {
    if (mini.isVisible) { restoreMain(YES); return; }
    if (!mainWindow) return;
    if (!mini) {
        NSRect screen = NSScreen.mainScreen.visibleFrame;
        NSRect initial = NSMakeRect(NSMaxX(screen)-504.,NSMinY(screen)+36.,480.,72.);
        mini = [[NSPanel alloc] initWithContentRect:initial styleMask:NSWindowStyleMaskBorderless | NSWindowStyleMaskNonactivatingPanel
            backing:NSBackingStoreBuffered defer:NO];
        mini.title = @"BiliMusic 迷你播放器";
        mini.level = NSFloatingWindowLevel;
        mini.hidesOnDeactivate = NO;
        mini.becomesKeyOnlyIfNeeded = YES;
        mini.movableByWindowBackground = YES;
        mini.releasedWhenClosed = NO;
        mini.opaque = NO;
        mini.hasShadow = YES;
        mini.backgroundColor = NSColor.clearColor;
        mini.collectionBehavior = NSWindowCollectionBehaviorCanJoinAllSpaces | NSWindowCollectionBehaviorFullScreenAuxiliary;
        [mini setFrameUsingName:@"BiliMusicMiniPlayer"];
        NSRect restored=mini.frame;
        // Retain the dragged position but migrate old prototype dimensions.
        restored.size=initial.size;
        [mini setFrame:restored display:NO];
        BOOL onscreen = NO;
        for (NSScreen *s in NSScreen.screens) if (NSIntersectsRect(mini.frame,s.visibleFrame)) { onscreen=YES; break; }
        if (!onscreen) [mini setFrame:initial display:NO];
        NSView *base = [[NSView alloc] initWithFrame:NSMakeRect(0.,0.,480.,72.)];
        base.wantsLayer = YES;
        base.layer.cornerRadius = 16.;
        base.layer.borderWidth = 1.;
        base.layer.masksToBounds = YES;
        mini.contentView = base;
        actions = [BMAudioMiniActions new];
        strip=[[NSView alloc] initWithFrame:NSMakeRect(0,0,480,72)];
        [base addSubview:strip];
        queueTracks=[NSMutableArray new];
        queuePane=[[NSView alloc] initWithFrame:NSMakeRect(12,8,456,224)];
        queuePane.hidden=YES;
        [base addSubview:queuePane];
        queueLine=[[NSView alloc] initWithFrame:NSMakeRect(0,223,456,1)];
        queueLine.wantsLayer=YES;
        [queuePane addSubview:queueLine];
        queueHeading=[NSTextField labelWithString:@"播放队列"];
        queueHeading.font=[NSFont systemFontOfSize:11. weight:NSFontWeightMedium];
        queueHeading.frame=NSMakeRect(11,195,130,16);
        [queuePane addSubview:queueHeading];
        queueCount=[NSTextField labelWithString:@"0 首"];
        queueCount.frame=NSMakeRect(353,195,91,16);
        queueCount.alignment=NSTextAlignmentRight;
        queueCount.font=[NSFont monospacedDigitSystemFontOfSize:10. weight:NSFontWeightRegular];
        [queuePane addSubview:queueCount];
        queueScroll=[[NSScrollView alloc] initWithFrame:NSMakeRect(0,0,456,187)];
        queueScroll.hasVerticalScroller=YES;
        queueScroll.scrollerStyle=NSScrollerStyleOverlay;
        queueScroll.drawsBackground=NO;
        queueScroll.accessibilityLabel=@"迷你播放队列";
        queueTable=[[BMMiniQueueTable alloc] initWithFrame:queueScroll.bounds];
        queueTable.headerView=nil;
        queueTable.rowHeight=38.;
        queueTable.style=NSTableViewStylePlain;
        queueTable.columnAutoresizingStyle=NSTableViewNoColumnAutoresizing;
        queueTable.intercellSpacing=NSMakeSize(0,2);
        queueTable.selectionHighlightStyle=NSTableViewSelectionHighlightStyleRegular;
        queueTable.allowsMultipleSelection=NO;
        queueTable.backgroundColor=NSColor.clearColor;
        NSArray *names=@[@"number",@"title",@"length"], *widths=@[@34,@354,@64];
        for (NSInteger i=0;i<3;i++) {
            NSTableColumn *column=[[NSTableColumn alloc] initWithIdentifier:names[i]];
            column.minWidth=column.maxWidth=column.width=[widths[i] doubleValue];
            column.resizingMask=NSTableColumnNoResizing;
            [queueTable addTableColumn:column];
        }
        queueTable.dataSource=actions;
        queueTable.delegate=actions;
        queueTable.target=actions;
        queueTable.action=@selector(choose:);
        queueScroll.documentView=queueTable;
        [queuePane addSubview:queueScroll];
        queueEmpty=[NSTextField labelWithString:@"暂无歌曲"];
        queueEmpty.frame=NSMakeRect(0,99,456,16);
        queueEmpty.alignment=NSTextAlignmentCenter;
        [queuePane addSubview:queueEmpty];
        iconButton(strip, 6, 39, 14, @"xmark", @"隐藏迷你播放器", @selector(close:), 0).frame=NSMakeRect(6,39,14,20);
        iconButton(strip, 6, 19, 14, @"arrow.up.left.and.arrow.down.right", @"恢复完整窗口", @selector(restore:), 0).frame=NSMakeRect(6,19,14,20);
        cover = [[NSImageView alloc] initWithFrame:NSMakeRect(27, 17, 42, 42)];
        cover.wantsLayer = YES;
        cover.layer.cornerRadius = 9.;
        cover.layer.masksToBounds = YES;
        cover.imageScaling = NSImageScaleAxesIndependently;
        cover.accessibilityLabel = @"歌曲封面";
        [strip addSubview:cover];
        coverHit = [[BMAudioMiniButton alloc] initWithFrame:cover.frame];
        coverHit.bordered = NO;
        coverHit.title = @"";
        coverHit.target = actions;
        coverHit.action = @selector(words:);
        coverHit.toolTip = coverHit.accessibilityLabel = @"小窗内歌词";
        [strip addSubview:coverHit];
        titleField = [NSTextField labelWithString:@"BiliMusic"];
        titleField.frame = NSMakeRect(76, 45, 205, 17);
        titleField.font = [NSFont systemFontOfSize:13 weight:NSFontWeightSemibold];
        titleField.lineBreakMode = NSLineBreakByTruncatingTail;
        [strip addSubview:titleField];
        subField = [NSTextField labelWithString:@""];
        subField.frame = NSMakeRect(76, 27, 205, 15);
        subField.font = [NSFont systemFontOfSize:11];
        subField.lineBreakMode = NSLineBreakByTruncatingTail;
        [strip addSubview:subField];
        heart = iconButton(strip, 282, 31, 24, @"heart", @"喜欢", @selector(dispatch:), MiniFavorite);
        previous = iconButton(strip, 306, 31, 24, @"backward.end.fill", @"上一首", @selector(dispatch:), MiniPrevious);
        play = iconButton(strip, 330, 31, 30, @"play.fill", @"播放", @selector(dispatch:), MiniToggle);
        next = iconButton(strip, 360, 31, 24, @"forward.end.fill", @"下一首", @selector(dispatch:), MiniNext);
        queueButton=iconButton(strip, 384, 31, 24, @"list.bullet", @"播放队列", @selector(dispatch:), MiniQueue);
        words = iconButton(strip, 408, 31, 24, @"captions.bubble", @"显示桌面悬浮歌词", @selector(dispatch:), MiniFloatingLyrics);
        volumeButton = iconButton(strip, 432, 31, 30, @"speaker.wave.2", @"音量", @selector(showVolume:), 0);
        timeline = slider(strip, NSMakeRect(75, 7, 390, 16), NO);
        NSViewController *volumeView = [NSViewController new];
        volumeView.view = [[NSView alloc] initWithFrame:NSMakeRect(0, 0, 164, 32)];
        volume = slider(volumeView.view, NSMakeRect(11, 7, 111, 18), YES);
        volumePercent = [NSTextField labelWithString:@"0%"];
        volumePercent.font = [NSFont monospacedDigitSystemFontOfSize:11 weight:NSFontWeightRegular];
        volumePercent.alignment = NSTextAlignmentRight;
        volumePercent.frame = NSMakeRect(123, 8, 30, 15);
        [volumeView.view addSubview:volumePercent];
        volumePopover = [NSPopover new];
        volumePopover.behavior = NSPopoverBehaviorTransient;
        volumePopover.contentSize = NSMakeSize(164,32);
        volumePopover.contentViewController = volumeView;
    }
    mainHiddenForMini=YES;
    [mainWindow orderOut:nil];
    [mini orderFrontRegardless];
}
int bm_mini_visible(void) { return mini.isVisible; }
unsigned bm_mini_take_command(void) { unsigned value=commands; commands=0; return value; }
int bm_mini_take_queue(void) { NSInteger value=queuedIndex; queuedIndex=-1; return (int)value; }
double bm_mini_take_seek(void) { double value=pendingSeek; pendingSeek=-1.; return value; }
double bm_mini_take_volume(void) { double value=pendingVolume; pendingVolume=-1.; return value; }
void bm_mini_queue_clear(void) { [queueTracks removeAllObjects]; activeQueueIndex=-1; }
void bm_mini_queue_item(const char *itemTitle, const char *duration, int index, int current) {
    [queueTracks addObject:@[string(itemTitle),string(duration)]];
    if (current) activeQueueIndex=index;
}
void bm_mini_queue_finish(void) {
    queueCount.stringValue=[NSString stringWithFormat:@"%lu 首",(unsigned long)queueTracks.count];
    queueEmpty.hidden=queueTracks.count>0;
    [queueTable reloadData];
    if (queueExpanded && activeQueueIndex>=0) [queueTable scrollRowToVisible:activeQueueIndex];
}
void bm_mini_state(const char *title, const char *artist, const char *lyric, int ready, int active,
                  int favorite, int light, int floatingLyrics, double progress, double loudness) {
    if (!mini.isVisible) return;
    NSString *line=string(lyric);
    NSString *detail=(lyricsVisible && line.length) ? line : string(artist);
    if (![titleField.stringValue isEqualToString:string(title)]) {
        titleField.stringValue=string(title);
        titleField.toolTip=titleField.stringValue;
    }
    if (![subField.stringValue isEqualToString:detail]) subField.stringValue=detail;
    setSymbol(play,active ? @"pause.fill" : @"play.fill",active ? @"暂停" : @"播放");
    setSymbol(heart,favorite ? @"heart.fill" : @"heart",favorite ? @"取消喜欢" : @"喜欢");
    BOOL themeChanged = lightTheme != light;
    lightTheme=light;
    mini.contentView.layer.backgroundColor=ink(light ? 0xf9fbfd : 0x142330).CGColor;
    volumePopover.appearance=[NSAppearance appearanceNamed:light ? NSAppearanceNameAqua : NSAppearanceNameDarkAqua];
    mini.contentView.layer.borderColor=ink(light ? 0xd7e2ea : 0x354b5b).CGColor;
    titleField.textColor=ink(light ? 0x152938 : 0xe9f3f8);
    subField.textColor=ink(light ? 0x536b7d : 0xa4b4c2);
    for (NSView *v in strip.subviews) if ([v isKindOfClass:NSButton.class]) {
        ((NSButton *)v).contentTintColor=ink(light ? 0x587083 : 0xa4b4c2);
    }
    queueHeading.textColor=queueEmpty.textColor=ink(light ? 0x536b7d : 0xa4b4c2);
    queueCount.textColor=ink(light ? 0x5c7181 : 0x93a4b5);
    queueLine.layer.backgroundColor=ink(light ? 0xd7e2ea : 0x354b5b).CGColor;
    if (themeChanged) [queueTable reloadData];
    if (queueExpanded) queueButton.contentTintColor=ink(light ? 0x087d91 : 0x55daea);
    play.contentTintColor=ink(light ? 0x1b374a : 0xf1f7fd);
    heart.contentTintColor=ink(favorite ? 0xf07162 : light ? 0x536b7d : 0xa4b4c2);
    setSymbol(words, @"captions.bubble", floatingLyrics ? @"关闭桌面悬浮歌词" : @"显示桌面悬浮歌词");
    words.state=floatingLyrics ? NSControlStateValueOn : NSControlStateValueOff;
    words.accessibilityValue=@(floatingLyrics != 0);
    words.contentTintColor=ink(floatingLyrics ? 0x24abc2 : light ? 0x536b7d : 0xa4b4c2);
    previous.enabled=next.enabled=play.enabled=heart.enabled=words.enabled=ready;
    timeline.enabled=ready;
    if (!draggingTimeline) timeline.doubleValue=progress;
    if (!draggingVolume) volume.doubleValue=loudness;
    volumePercent.stringValue=[NSString stringWithFormat:@"%d%%",(int)lround(volume.doubleValue*100.)];
}
void bm_mini_art(const unsigned char *bytes, size_t length) {
    if (!mini.isVisible) return;
    NSImage *image=length ? [[NSImage alloc] initWithData:[NSData dataWithBytes:bytes length:length]] : nil;
    cover.image=image ?: [NSImage imageWithSystemSymbolName:@"music.note" accessibilityDescription:@"音乐"];
    cover.contentTintColor=image ? nil : ink(0x5d8299);
    cover.layer.backgroundColor=ink(image ? 0x192c39 : 0xdbe8f0).CGColor;
}

extern int bm_lyrics_panel_visible(void);
extern int bm_lyrics_panel_fixture_transparency(void);
extern void bm_lyrics_panel(int action);

static BOOL fixtureSliderGeometry(NSSlider *input) {
    BMAudioMiniSliderCell *cell=(BMAudioMiniSliderCell *)input.cell;
    if (NSHeight(input.bounds)<16.) return NO;
    NSBitmapImageRep *image=[[NSBitmapImageRep alloc] initWithBitmapDataPlanes:NULL pixelsWide:400 pixelsHigh:24
        bitsPerSample:8 samplesPerPixel:4 hasAlpha:YES isPlanar:NO colorSpaceName:NSCalibratedRGBColorSpace
        bytesPerRow:0 bitsPerPixel:0];
    NSGraphicsContext *context=[NSGraphicsContext graphicsContextWithBitmapImageRep:image];
    [NSGraphicsContext saveGraphicsState];
    NSGraphicsContext.currentContext=context;
    const double old=input.doubleValue;
    const BOOL wasHot=cell.pointerInside;
    const BOOL wasDragging=cell.dragging;
    cell.pointerInside=NO;
    cell.dragging=NO;
    BOOL valid=YES;
    CGFloat last=-INFINITY;
    for (int i=0;i<=4;i++) {
        input.doubleValue=i / 4.;
        [cell drawWithFrame:input.bounds inView:input];
        NSPoint idle=cell.fixtureEndpoint;
        CGFloat idleSize=cell.fixtureDotSize;
        if (fabs(idle.y-NSMidY(cell.fixtureTrack))>.001 ||
            (i>0 && fabs(idle.x-cell.fixtureFillEnd)>.001) ||
            (i>0 && idle.x<=last) ||
            idle.x<NSMinX(cell.fixtureTrack) || idle.x>NSMaxX(cell.fixtureTrack) ||
            (i==0 && cell.fixturePaintedFill!=0.) ||
            (i==4 && fabs(cell.fixturePaintedFill-NSWidth(cell.fixtureTrack))>.001)) valid=NO;
        cell.pointerInside=YES;
        [cell drawWithFrame:input.bounds inView:input];
        if (!NSEqualPoints(idle,cell.fixtureEndpoint) || cell.fixtureDotSize < idleSize) valid=NO;
        cell.pointerInside=NO;
        last=idle.x;
    }
    input.doubleValue=old;
    cell.pointerInside=wasHot;
    cell.dragging=wasDragging;
    [NSGraphicsContext restoreGraphicsState];
    input.needsDisplay=YES;
    return valid;
}

static void fixturePointer(BMAudioMiniSlider *slider, NSEventType type, CGFloat x) {
    NSPoint point=[slider convertPoint:NSMakePoint(x,NSMidY(slider.bounds)) toView:nil];
    NSEvent *event=[NSEvent mouseEventWithType:type location:point modifierFlags:0 timestamp:0
        windowNumber:slider.window.windowNumber context:nil eventNumber:0 clickCount:1 pressure:1.];
    if (type==NSEventTypeLeftMouseDown) [slider mouseDown:event];
    else if (type==NSEventTypeLeftMouseDragged) [slider mouseDragged:event];
    else [slider mouseUp:event];
}
static BOOL fixtureRealTimelinePointer(void) {
    BMAudioMiniSlider *slider=(BMAudioMiniSlider *)timeline;
    CGFloat left=NSMinX(slider.bounds)+1., right=NSMaxX(slider.bounds)-1.;
    double volumeBefore=volume.doubleValue;
    fixturePointer(slider,NSEventTypeLeftMouseDown,right);
    if (pendingSeek!=1.) return NO;
    fixturePointer(slider,NSEventTypeLeftMouseDragged,right+50.);
    if (pendingSeek!=1.) return NO;
    fixturePointer(slider,NSEventTypeLeftMouseDragged,left-50.);
    if (pendingSeek!=0.) return NO;
    fixturePointer(slider,NSEventTypeLeftMouseUp,left);
    return pendingSeek==0. && timeline.doubleValue==0. && volumeBefore==volume.doubleValue && !draggingTimeline;
}

int bm_mini_fixture_probe(int stage) {
    if (!getenv("BM_ISOLATED_FIXTURE")) return 0;
    if (stage==0) {
        if (!mainWindow || mainWindow.isVisible || !mini.isVisible || mini.level!=NSFloatingWindowLevel || mini.hidesOnDeactivate ||
            !cover.image || titleField.stringValue.length==0 || queueTracks.count!=2 || activeQueueIndex!=0)
            return 0;
        const char *capture=getenv("BM_MINI_FIXTURE_PNG");
        if (capture) {
            NSView *v=mini.contentView;
            [v displayIfNeeded];
            NSBitmapImageRep *bitmap=[v bitmapImageRepForCachingDisplayInRect:v.bounds];
            [v cacheDisplayInRect:v.bounds toBitmapImageRep:bitmap];
            NSData *png=[bitmap representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
            if (![png writeToFile:string(capture) atomically:YES]) return 0;
        }
        if (NSWidth(mini.frame)!=480. || NSHeight(mini.frame)!=72. ||
            [timeline.cell class]!=BMAudioMiniSliderCell.class || NSWidth(timeline.frame)<380. ||
            volumePopover.isShown || !fixtureSliderGeometry(timeline) || !fixtureSliderGeometry(volume)) return 0;
        BOOL originalTheme=lightTheme;
        lightTheme=YES;
        BOOL lightPass=fixtureSliderGeometry(timeline) && fixtureSliderGeometry(volume);
        lightTheme=NO;
        BOOL darkPass=fixtureSliderGeometry(timeline) && fixtureSliderGeometry(volume);
        lightTheme=originalTheme;
        if (!lightPass || !darkPass) return 0;
        fprintf(stderr, "fixture mini sliders: aligned=true endpoints=true hover_geometry_stable=true hit_areas=16/18 zero_fill_light_dark=true\n");
        [play performClick:nil];
        return 1;
    }
    if (stage==1) { [next performClick:nil]; return 1; }
    if (stage==2) { [previous performClick:nil]; return 1; }
    if (stage==3) {
        [heart performClick:nil];
        timeline.doubleValue=.45;
        [actions seek:timeline];
        volume.doubleValue=.27;
        [actions volume:volume];
        return 1;
    }
    if (stage==4) {
        [queueButton performClick:nil];
        if (!queueExpanded || NSWidth(mini.frame)!=480. || NSHeight(mini.frame)!=304. ||
            queuePane.hidden || queueScroll.documentView!=queueTable || queueTable.numberOfRows!=2 ||
            NSMinY(strip.frame)!=232. || mini.level!=NSFloatingWindowLevel) return 0;
        BMMiniQueueRow *playing=(BMMiniQueueRow *)[queueTable rowViewAtRow:0 makeIfNecessary:YES];
        BMMiniQueueRow *rowTwo=(BMMiniQueueRow *)[queueTable rowViewAtRow:1 makeIfNecessary:YES];
        BMMiniQueueCell *name=(BMMiniQueueCell *)[queueTable viewAtColumn:1 row:0 makeIfNecessary:YES];
        BMMiniQueueCell *duration=(BMMiniQueueCell *)[queueTable viewAtColumn:2 row:1 makeIfNecessary:YES];
        [duration layoutSubtreeIfNeeded];
        if (![playing isKindOfClass:BMMiniQueueRow.class] || !playing.currentTrack || rowTwo.currentTrack ||
            queueTable.rowHeight!=38. || name.textField.lineBreakMode!=NSLineBreakByTruncatingTail ||
            duration.textField.alignment!=NSTextAlignmentRight || NSWidth(duration.textField.bounds)<40. ||
            ![duration.textField.stringValue isEqualToString:@"0:24"] ||
            ![name.textField.accessibilityLabel hasPrefix:@"正在播放："]) {
            fprintf(stderr,"fixture queue stage detail: row=%s current=%d row2=%s current2=%d height=%f name=%s truncate=%ld duration=%s alignment=%ld access=%s\n",
               NSStringFromClass(playing.class).UTF8String, playing.currentTrack, NSStringFromClass(rowTwo.class).UTF8String, rowTwo.currentTrack, queueTable.rowHeight,
               NSStringFromClass(name.class).UTF8String, (long)name.textField.lineBreakMode, NSStringFromClass(duration.class).UTF8String,
               (long)duration.textField.alignment, name.textField.accessibilityLabel.UTF8String);
            return 0;
        }
        NSEvent *motion=[NSEvent mouseEventWithType:NSEventTypeMouseMoved location:NSZeroPoint modifierFlags:0
            timestamp:0 windowNumber:mini.windowNumber context:nil eventNumber:0 clickCount:0 pressure:0];
        [playing mouseExited:motion];
        [rowTwo mouseEntered:motion];
        if (!rowTwo.hovered || playing.hovered) return 0;
        fprintf(stderr,"fixture mini queue styling: compact_rows=38 rounded_current=true hover=true truncated_title=true right_aligned_duration=true accessibility_current=true\n");
        const char *capture=getenv("BM_MINI_EXPANDED_PNG");
        if (capture) {
            NSView *v=mini.contentView;
            [v displayIfNeeded];
            NSBitmapImageRep *bitmap=[v bitmapImageRepForCachingDisplayInRect:v.bounds];
            [v cacheDisplayInRect:v.bounds toBitmapImageRep:bitmap];
            if (![[bitmap representationUsingType:NSBitmapImageFileTypePNG properties:@{}] writeToFile:string(capture) atomically:YES]) return 0;
        }
        [rowTwo mouseExited:motion];
        NSRect row=[queueTable rectOfRow:1];
        NSPoint point=[queueTable convertPoint:NSMakePoint(45,NSMidY(row)) toView:nil];
        NSEvent *down=[NSEvent mouseEventWithType:NSEventTypeLeftMouseDown location:point modifierFlags:0 timestamp:0 windowNumber:mini.windowNumber context:nil eventNumber:1 clickCount:1 pressure:1];
        NSEvent *up=[NSEvent mouseEventWithType:NSEventTypeLeftMouseUp location:point modifierFlags:0 timestamp:0 windowNumber:mini.windowNumber context:nil eventNumber:2 clickCount:1 pressure:0];
        [NSApp postEvent:up atStart:YES];
        [queueTable mouseDown:down];
        return queuedIndex==1;
    }
    if (stage==5) {
        if (activeQueueIndex!=1 || !queueExpanded) return 0;
        [queueButton performClick:nil];
        if (queueExpanded || NSHeight(mini.frame)!=72. || !queuePane.hidden || NSMinY(strip.frame)!=0.) return 0;
        [queueButton performClick:nil];
        if (!queueExpanded || activeQueueIndex!=1 || NSHeight(mini.frame)!=304.) return 0;
        [queueButton performClick:nil];
        [actions restore:nil];
        return !mini.isVisible && mainWindow.isVisible && !mainHiddenForMini;
    }
    if (stage==6) {
        if (mini.isVisible || !mainWindow.isVisible) return 0;
        bm_mini_toggle();
        if (!mini.isVisible || mainWindow.isVisible) return 0;
        [actions close:nil];
        if (mini.isVisible || mainWindow.isVisible) return 0;
        // Exercise the same macOS recovery notification used when activation occurs with auxiliary windows.
        [NSNotificationCenter.defaultCenter postNotificationName:NSApplicationDidBecomeActiveNotification object:NSApp];
        if (!mini.isVisible || mainWindow.isVisible) return 0;
        [actions close:nil];
        bm_mini_reopen_main();
        if (!mini.isVisible || mainWindow.isVisible) return 0;
        [actions restore:nil];
        return !mini.isVisible && mainWindow.isVisible && !mainHiddenForMini;
    }
    if (stage==7 || stage==13) {
        bm_mini_toggle();
        return mini.isVisible && !mainWindow.isVisible;
    }
    if (!mini.isVisible || mainWindow.isVisible) return 0;
    if (stage==8) {
        if (bm_lyrics_panel_visible() || words.state!=NSControlStateValueOff || !lyricsVisible) return 0;
        [coverHit performClick:nil];
        if (lyricsVisible || bm_lyrics_panel_visible() || words.state!=NSControlStateValueOff) return 0;
        [words performClick:nil];
        return commands==MiniFloatingLyrics;
    }
    if (stage==9) {
        if (!bm_lyrics_panel_visible() || words.state!=NSControlStateValueOn || lyricsVisible ||
            bm_lyrics_panel_fixture_transparency()!=7) return 0;
        // Native desktop window close action, independently of the mini glyph.
        bm_lyrics_panel(0);
        return !bm_lyrics_panel_visible();
    }
    if (stage==10) {
        if (bm_lyrics_panel_visible() || words.state!=NSControlStateValueOff || lyricsVisible) return 0;
        [words performClick:nil];
        return commands==MiniFloatingLyrics;
    }
    if (stage==11) {
        if (!bm_lyrics_panel_visible() || words.state!=NSControlStateValueOn) return 0;
        [words performClick:nil];
        return commands==MiniFloatingLyrics;
    }
    if (stage==12) {
        if (bm_lyrics_panel_visible() || words.state!=NSControlStateValueOff || lyricsVisible) return 0;
        [coverHit performClick:nil];
        if (!lyricsVisible || bm_lyrics_panel_visible() || words.state!=NSControlStateValueOff) return 0;
        [actions restore:nil];
        return !mini.isVisible && mainWindow.isVisible;
    }
    if (stage==14) {
        [play performClick:nil];
        return fixtureRealTimelinePointer();
    }
    if (stage==15) {
        if (timeline.doubleValue>.002 || !mini.isVisible || mainWindow.isVisible) return 0;
        [actions restore:nil];
        return !mini.isVisible && mainWindow.isVisible;
    }
    return 0;
}

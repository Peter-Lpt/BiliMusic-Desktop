#import <AppKit/AppKit.h>

#import <QuartzCore/QuartzCore.h>

@interface BMLyricLine : NSView
@property(nonatomic, strong) NSTextField *label;
@property(nonatomic) BOOL active;
@property(nonatomic) BOOL fullMotion;
@property(nonatomic) BOOL pendingHandoff;
@property(nonatomic) CGFloat laidOutWidth;
- (instancetype)initActive:(BOOL)active;
- (void)setLine:(NSString *)line;
@end

@implementation BMLyricLine
- (instancetype)initActive:(BOOL)active {
    if ((self = [super initWithFrame:NSZeroRect])) {
        self.active = active;
        self.laidOutWidth = -1.;
        self.translatesAutoresizingMaskIntoConstraints = NO;
        self.wantsLayer = YES;
        self.layer.masksToBounds = YES;
        self.label = [NSTextField labelWithString:@""];
        self.label.alignment = active ? NSTextAlignmentLeft : NSTextAlignmentRight;
        self.label.maximumNumberOfLines = 1;
        self.label.lineBreakMode = NSLineBreakByTruncatingTail;
        self.label.font = [NSFont systemFontOfSize:28. weight:NSFontWeightSemibold];
        self.label.textColor = active
            ? [NSColor colorWithSRGBRed:180./255. green:243./255. blue:233./255. alpha:1.]
            : [NSColor colorWithSRGBRed:145./255. green:166./255. blue:181./255. alpha:1.];
        self.label.wantsLayer = YES;
        [self addSubview:self.label];
    }
    return self;
}
- (void)setLine:(NSString *)line {
    BOOL fullMotion = !NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion;
    BOOL changed = ![line isEqualToString:self.label.stringValue];
    if (!changed && self.fullMotion == fullMotion) return;
    self.pendingHandoff = changed && fullMotion && (line.length || self.label.stringValue.length);
    self.fullMotion = fullMotion;
    self.label.stringValue = line;
    self.laidOutWidth = -1.;
    self.needsLayout = YES;
}
- (void)layout {
    [super layout];
    CGFloat width = NSWidth(self.bounds);
    if (width < 1. || width == self.laidOutWidth) return;
    self.laidOutWidth = width;
    CGFloat natural = ceil([self.label.stringValue sizeWithAttributes:@{NSFontAttributeName:self.label.font}].width) + 8.;
    BOOL marquee = self.active && self.fullMotion && natural > width;
    CGFloat labelWidth = marquee ? natural : width;
    self.label.alignment = (marquee || self.active) ? NSTextAlignmentLeft : NSTextAlignmentRight;
    self.label.frame = NSMakeRect(0., 0., labelWidth, NSHeight(self.bounds));
    if (self.pendingHandoff) {
        self.pendingHandoff = NO;
        CABasicAnimation *fade = [CABasicAnimation animationWithKeyPath:@"opacity"];
        fade.fromValue = @.52;
        fade.toValue = @1.;
        fade.duration = .22;
        fade.timingFunction = [CAMediaTimingFunction functionWithName:kCAMediaTimingFunctionEaseOut];
        [self.label.layer addAnimation:fade forKey:@"lyric-handoff"];
    } else if (!self.fullMotion) {
        [self.label.layer removeAnimationForKey:@"lyric-handoff"];
    }
    if (self.label.stringValue.length && getenv("BM_ISOLATED_FIXTURE")) {
        fprintf(stderr, "fixture lyric layout: width=%.0f text=%.0f marquee=%d handoff=%d row=%s align=%s size=%.0f shadow=%.2f\n",
            width, natural, marquee, [self.label.layer animationForKey:@"lyric-handoff"] != nil,
            self.active ? "current" : "next",
            self.label.alignment == NSTextAlignmentLeft ? "left" : "right",
            self.label.font.pointSize, [self.label.shadow.shadowColor alphaComponent]);
    }
    [self.label.layer removeAnimationForKey:@"long-lyric"];
    if (marquee) {
        CGFloat overflow = natural - width;
        CFTimeInterval speed = MAX(1.0, overflow / 76.);
        CAKeyframeAnimation *pan = [CAKeyframeAnimation animationWithKeyPath:@"transform.translation.x"];
        pan.values = @[@0., @0., @(-overflow), @(-overflow)];
        pan.duration = .55 + speed + .5;
        pan.keyTimes = @[@0., @(.55 / pan.duration), @((.55 + speed) / pan.duration), @1.];
        pan.calculationMode = kCAAnimationLinear;
        pan.fillMode = kCAFillModeForwards;
        pan.removedOnCompletion = NO;
        [self.label.layer addAnimation:pan forKey:@"long-lyric"];
    }
}
@end

// Called only by the application's foreground thread.
static NSPanel *panel, *unlockPanel;
static BMLyricLine *currentLine, *followingLine;
static NSView *topChrome, *bottomChrome;
static NSView *dragChrome, *lockChrome, *closeChrome;
static NSButton *playButton, *smallerButton, *largerButton;
static NSTextField *sizeLabel;
static NSTimer *hoverTimer;
static BOOL panelLocked, controlsVisible;
static unsigned pendingActions;
static NSInteger fontSize;
static NSLayoutConstraint *currentHeight, *followingHeight, *currentCenter;
static void updateHover(void);
void bm_lyrics_panel(int action);

@interface BMOverlayButton : NSButton
@end
@implementation BMOverlayButton
- (BOOL)acceptsFirstMouse:(NSEvent *)event { (void)event; return YES; }
@end

@interface BMOverlayBase : NSView
@end
@implementation BMOverlayBase
- (BOOL)acceptsFirstMouse:(NSEvent *)event { (void)event; return YES; }
- (void)mouseDown:(NSEvent *)event {
    if (!panelLocked) [self.window performWindowDragWithEvent:event];
}
@end

static NSColor *chromeColor(void) {
    return [NSColor colorWithSRGBRed:75./255. green:98./255. blue:118./255. alpha:.58];
}

static void updateFont(void) {
    fontSize = MAX(18, MIN(48, fontSize));
    currentLine.label.font = [NSFont systemFontOfSize:fontSize weight:NSFontWeightSemibold];
    followingLine.label.font = currentLine.label.font;
    currentLine.laidOutWidth = followingLine.laidOutWidth = -1.;
    currentLine.needsLayout = followingLine.needsLayout = YES;
    currentHeight.constant = followingHeight.constant = ceil(fontSize * 1.12);
    currentCenter.constant = (followingHeight.constant + 1.) / 2.;
    NSSize minimum = NSMakeSize(300., MAX(122., currentHeight.constant + followingHeight.constant + 64.));
    panel.contentMinSize = minimum;
    NSRect frame = panel.frame;
    if (NSHeight(frame) < minimum.height) {
        frame.size.height = minimum.height;
        [panel setFrame:frame display:YES];
    }
    sizeLabel.stringValue = [NSString stringWithFormat:@"%ld", (long)fontSize];
    smallerButton.enabled = fontSize > 18;
    largerButton.enabled = fontSize < 48;
}

@interface BMOverlayActions : NSObject
- (void)closePanel:(id)sender;
- (void)lockPanel:(id)sender;
- (void)unlockPanel:(id)sender;
- (void)playback:(NSButton *)sender;
- (void)changeSize:(NSButton *)sender;
@end
@implementation BMOverlayActions
- (void)closePanel:(id)sender { (void)sender; bm_lyrics_panel(0); }
- (void)lockPanel:(id)sender { (void)sender; bm_lyrics_panel(2); }
- (void)unlockPanel:(id)sender { (void)sender; bm_lyrics_panel(3); }
- (void)playback:(NSButton *)sender { pendingActions |= (unsigned)sender.tag; }
- (void)changeSize:(NSButton *)sender {
    fontSize += sender.tag;
    updateFont();
    [NSUserDefaults.standardUserDefaults setInteger:fontSize forKey:@"BiliMusicLyricsFontSize"];
}
@end

static NSButton *button(NSString *title, NSString *accessibility, id target, SEL action, NSInteger tag) {
    NSButton *b = [BMOverlayButton buttonWithTitle:title target:target action:action];
    b.translatesAutoresizingMaskIntoConstraints = NO;
    b.bordered = NO;
    b.font = [NSFont systemFontOfSize:12. weight:NSFontWeightSemibold];
    b.contentTintColor = NSColor.whiteColor;
    b.toolTip = accessibility;
    b.accessibilityLabel = accessibility;
    b.tag = tag;
    b.wantsLayer = YES;
    b.layer.cornerRadius = 7.;
    b.layer.backgroundColor = chromeColor().CGColor;
    [b.heightAnchor constraintEqualToConstant:25.].active = YES;
    return b;
}

static void updateHoverAt(NSPoint pointer) {
    if (!panel.isVisible) return;
    NSRect frame = panel.frame;
    BOOL over = NSMouseInRect(pointer, frame, NO);
    BOOL reveal = over && !panelLocked;
    if (reveal != controlsVisible) {
        // The native hover timer does not need a visible surface. Only when
        // hovering unlocked keep a tiny capture surface for drag/resize.
        panel.contentView.layer.backgroundColor = (reveal
            ? [NSColor colorWithWhite:0. alpha:.02] : NSColor.clearColor).CGColor;
        controlsVisible = reveal;
        topChrome.hidden = bottomChrome.hidden = !reveal;
        if (reveal && !NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion) {
            CABasicAnimation *fade = [CABasicAnimation animationWithKeyPath:@"opacity"];
            fade.fromValue = @0.;
            fade.toValue = @1.;
            fade.duration = .12;
            [topChrome.layer addAnimation:fade forKey:@"chrome"];
            [bottomChrome.layer addAnimation:fade forKey:@"chrome"];
        }
        if (getenv("BM_ISOLATED_FIXTURE"))
            fprintf(stderr, "fixture lyrics chrome: hover=%d controls=%d locked=%d\n", over, reveal, panelLocked);
    }
    BOOL capture = NO;
    if (reveal) {
        NSPoint cursor = [panel convertPointFromScreen:pointer];
        for (NSView *target in @[dragChrome, lockChrome, closeChrome, bottomChrome, currentLine, followingLine]) {
            NSPoint local = [target convertPoint:cursor fromView:nil];
            if (NSMouseInRect(local, target.bounds, target.isFlipped)) {
                capture = YES;
                break;
            }
        }
        // Retain the native right/lower resize edge as an intentional interactive area.
        capture |= cursor.x >= NSWidth(frame) - 5. || cursor.y <= 4.;
    }
    panel.ignoresMouseEvents = !capture;
    BOOL revealUnlock = panelLocked && over;
    if (revealUnlock) {
        NSRect unlockFrame = NSMakeRect(NSMaxX(frame) - 78., NSMaxY(frame) - 31., 64., 25.);
        [unlockPanel setFrame:unlockFrame display:YES];
        if (!unlockPanel.isVisible) {
            [unlockPanel orderFrontRegardless];
            if (getenv("BM_ISOLATED_FIXTURE")) fprintf(stderr, "fixture lyrics unlock badge: visible=1\n");
        }
    } else if (unlockPanel.isVisible) {
        [unlockPanel orderOut:nil];
        if (getenv("BM_ISOLATED_FIXTURE")) fprintf(stderr, "fixture lyrics unlock badge: visible=0\n");
    }
}

static void updateHover(void) { updateHoverAt(NSEvent.mouseLocation); }

void bm_lyrics_panel(int action) {
    if (action == 0) {
        [hoverTimer invalidate];
        hoverTimer = nil;
        pendingActions = 0;
        [unlockPanel orderOut:nil];
        if (panel) {
            [panel saveFrameUsingName:@"BiliMusicLyricsPanel"];
            [panel orderOut:nil];
        }
        return;
    }
    if (!panel && action != 1) return;
    if (!panel) {
        NSRect screen = NSScreen.mainScreen.visibleFrame;
        CGFloat width = MIN(640., NSWidth(screen) - 32.);
        NSRect initial = NSMakeRect(NSMidX(screen) - width / 2., NSMinY(screen) + 56., width, 122.);
        NSWindowStyleMask style = NSWindowStyleMaskBorderless | NSWindowStyleMaskNonactivatingPanel | NSWindowStyleMaskResizable;
        panel = [[NSPanel alloc] initWithContentRect:initial
            styleMask:style backing:NSBackingStoreBuffered defer:NO];
        panel.title = @"BiliMusic 悬浮歌词";
        panel.level = NSFloatingWindowLevel;
        panel.hidesOnDeactivate = NO;
        panel.becomesKeyOnlyIfNeeded = YES;
        panel.opaque = NO;
        // Only the glyphs have a shadow, not the transparent click surface.
        panel.hasShadow = NO;
        panel.releasedWhenClosed = NO;
        panel.backgroundColor = NSColor.clearColor;
        panel.collectionBehavior = NSWindowCollectionBehaviorCanJoinAllSpaces | NSWindowCollectionBehaviorFullScreenAuxiliary;
        panel.movableByWindowBackground = YES;
        panel.contentMinSize = NSMakeSize(300., 96.);
        panel.contentMaxSize = NSMakeSize(1200., 180.);
        [panel setFrameUsingName:@"BiliMusicLyricsPanel"];
        NSRect frame = panel.frame;
        BOOL onscreen = NO;
        for (NSScreen *display in NSScreen.screens) {
            if (NSIntersectsRect(frame, display.visibleFrame)) { onscreen = YES; break; }
        }
        if (!onscreen) [panel setFrame:initial display:NO];

        BMOverlayBase *base = [[BMOverlayBase alloc] initWithFrame:NSMakeRect(0., 0., width, 122.)];
        base.wantsLayer = YES;
        panel.contentView = base;
        base.layer.opaque = NO;
        base.layer.backgroundColor = NSColor.clearColor.CGColor;
        currentLine = [[BMLyricLine alloc] initActive:YES];
        followingLine = [[BMLyricLine alloc] initActive:NO];
        for (BMLyricLine *line in @[currentLine, followingLine]) {
            [base addSubview:line];
            NSShadow *shadow = [NSShadow new];
            shadow.shadowColor = [NSColor colorWithWhite:0. alpha:.44];
            shadow.shadowBlurRadius = 2.;
            shadow.shadowOffset = NSMakeSize(0., -1.);
            line.label.shadow = shadow;
        }
        static BMOverlayActions *actions;
        actions = [BMOverlayActions new];
        BMOverlayBase *drag = [BMOverlayBase new];
        drag.translatesAutoresizingMaskIntoConstraints = NO;
        drag.wantsLayer = YES;
        drag.layer.backgroundColor = chromeColor().CGColor;
        drag.layer.cornerRadius = 7.;
        NSTextField *dragLabel = [NSTextField labelWithString:@"✥  拖动悬浮歌词"];
        dragLabel.textColor = NSColor.whiteColor;
        dragLabel.font = [NSFont systemFontOfSize:12.];
        dragLabel.translatesAutoresizingMaskIntoConstraints = NO;
        [drag addSubview:dragLabel];
        [NSLayoutConstraint activateConstraints:@[
            [drag.heightAnchor constraintEqualToConstant:25.],
            [drag.widthAnchor constraintEqualToConstant:102.],
            [dragLabel.centerXAnchor constraintEqualToAnchor:drag.centerXAnchor],
            [dragLabel.centerYAnchor constraintEqualToAnchor:drag.centerYAnchor]
        ]];
        drag.toolTip = @"拖动歌词窗口";
        dragChrome = drag;
        NSView *spacer = [NSView new];
        spacer.translatesAutoresizingMaskIntoConstraints = NO;
        NSButton *lock = button(@"锁定", @"锁定悬浮歌词，点击穿透", actions, @selector(lockPanel:), 0);
        NSButton *close = button(@"×", @"关闭悬浮歌词", actions, @selector(closePanel:), 0);
        lockChrome = lock;
        closeChrome = close;
        [lock.widthAnchor constraintEqualToConstant:42.].active = YES;
        [close.widthAnchor constraintEqualToConstant:27.].active = YES;
        NSStackView *header = [NSStackView stackViewWithViews:@[drag, spacer, lock, close]];
        header.alignment = NSLayoutAttributeCenterY;
        header.spacing = 4.;
        header.translatesAutoresizingMaskIntoConstraints = NO;
        header.wantsLayer = YES;
        topChrome = header;

        NSButton *previous = button(@"◀|", @"上一首", actions, @selector(playback:), 1);
        playButton = button(@"▶", @"播放", actions, @selector(playback:), 2);
        NSButton *next = button(@"|▶", @"下一首", actions, @selector(playback:), 4);
        smallerButton = button(@"−", @"减小歌词字号", actions, @selector(changeSize:), -2);
        largerButton = button(@"+", @"增大歌词字号", actions, @selector(changeSize:), 2);
        for (NSButton *control in @[previous, playButton, next, smallerButton, largerButton]) {
            [control.widthAnchor constraintEqualToConstant:29.].active = YES;
        }
        sizeLabel = [NSTextField labelWithString:@"28"];
        sizeLabel.textColor = NSColor.whiteColor;
        sizeLabel.font = [NSFont monospacedDigitSystemFontOfSize:12. weight:NSFontWeightRegular];
        sizeLabel.alignment = NSTextAlignmentCenter;
        sizeLabel.translatesAutoresizingMaskIntoConstraints = NO;
        [sizeLabel.widthAnchor constraintEqualToConstant:24.].active = YES;
        NSStackView *footer = [NSStackView stackViewWithViews:@[previous, playButton, next, smallerButton, sizeLabel, largerButton]];
        footer.spacing = 4.;
        footer.alignment = NSLayoutAttributeCenterY;
        footer.edgeInsets = NSEdgeInsetsMake(2., 6., 2., 6.);
        footer.translatesAutoresizingMaskIntoConstraints = NO;
        footer.wantsLayer = YES;
        footer.layer.cornerRadius = 10.;
        footer.layer.backgroundColor = chromeColor().CGColor;
        bottomChrome = footer;
        topChrome.hidden = bottomChrome.hidden = YES;
        [base addSubview:topChrome];
        [base addSubview:bottomChrome];

        currentHeight = [currentLine.heightAnchor constraintEqualToConstant:35.];
        followingHeight = [followingLine.heightAnchor constraintEqualToConstant:29.];
        currentCenter = [currentLine.centerYAnchor constraintEqualToAnchor:base.centerYAnchor constant:14.];
        [NSLayoutConstraint activateConstraints:@[
            [topChrome.leadingAnchor constraintEqualToAnchor:base.leadingAnchor constant:14.],
            [topChrome.trailingAnchor constraintEqualToAnchor:base.trailingAnchor constant:-14.],
            [topChrome.topAnchor constraintEqualToAnchor:base.topAnchor constant:5.],
            [bottomChrome.centerXAnchor constraintEqualToAnchor:base.centerXAnchor],
            [bottomChrome.bottomAnchor constraintEqualToAnchor:base.bottomAnchor constant:-3.],
            [currentLine.leadingAnchor constraintEqualToAnchor:base.leadingAnchor constant:14.],
            [currentLine.trailingAnchor constraintEqualToAnchor:base.trailingAnchor constant:-14.],
            currentCenter, currentHeight, followingHeight,
            [followingLine.leadingAnchor constraintEqualToAnchor:currentLine.leadingAnchor],
            [followingLine.trailingAnchor constraintEqualToAnchor:currentLine.trailingAnchor],
            [followingLine.topAnchor constraintEqualToAnchor:currentLine.bottomAnchor constant:-1.]
        ]];
        fontSize = [NSUserDefaults.standardUserDefaults integerForKey:@"BiliMusicLyricsFontSize"];
        if (fontSize == 0) fontSize = 28;
        updateFont();

        unlockPanel = [[NSPanel alloc] initWithContentRect:NSMakeRect(0., 0., 64., 25.)
            styleMask:(NSWindowStyleMaskBorderless | NSWindowStyleMaskNonactivatingPanel)
            backing:NSBackingStoreBuffered defer:NO];
        unlockPanel.title = @"BiliMusic 解锁悬浮歌词";
        unlockPanel.level = NSFloatingWindowLevel + 1;
        unlockPanel.hidesOnDeactivate = NO;
        unlockPanel.becomesKeyOnlyIfNeeded = YES;
        unlockPanel.opaque = NO;
        unlockPanel.hasShadow = NO;
        unlockPanel.releasedWhenClosed = NO;
        unlockPanel.backgroundColor = NSColor.clearColor;
        unlockPanel.collectionBehavior = panel.collectionBehavior;
        NSButton *unlock = button(@"解锁", @"解锁悬浮歌词", actions, @selector(unlockPanel:), 0);
        unlockPanel.contentView = unlock;
    }
    if (action == 1) {
        panelLocked = NO;
        panel.ignoresMouseEvents = NO;
        controlsVisible = NO;
        panel.contentView.layer.backgroundColor = NSColor.clearColor.CGColor;
        topChrome.hidden = bottomChrome.hidden = YES;
        [panel orderFrontRegardless];
        [hoverTimer invalidate];
        hoverTimer = [NSTimer timerWithTimeInterval:.05 repeats:YES block:^(__unused NSTimer *timer) {
            updateHover();
        }];
        [NSRunLoop.mainRunLoop addTimer:hoverTimer forMode:NSRunLoopCommonModes];
    } else if (action == 2 || action == 3) {
        panelLocked = action == 2;
        panel.ignoresMouseEvents = panelLocked;
    }
    updateHover();
}

// Calls only our view logic with synthetic points, without moving the user's pointer.
int bm_lyrics_panel_fixture_transparency(void) {
    if (!getenv("BM_ISOLATED_FIXTURE") || !panel.isVisible) return 0;
    NSRect frame = panel.frame;
    NSPoint outside = NSMakePoint(NSMinX(frame) - 20., NSMinY(frame) - 20.);
    NSPoint inside = NSMakePoint(NSMidX(frame), NSMidY(frame));
    CALayer *surface = panel.contentView.layer;
    updateHoverAt(outside);
    int result = CGColorGetAlpha(surface.backgroundColor) == 0. && topChrome.hidden && bottomChrome.hidden ? 1 : 0;
    updateHoverAt(inside);
    if (!topChrome.hidden && !bottomChrome.hidden) result |= 2;
    updateHoverAt(outside);
    if (CGColorGetAlpha(surface.backgroundColor) == 0. && panel.ignoresMouseEvents) result |= 4;
    if (result == 7) fprintf(stderr, "fixture overlay transparency: idle_alpha=0 hover_controls=true exit_alpha=0 mouse_pass=true\n");
    updateHover();
    return result;
}

static NSColor *lyricRGB(unsigned rgb) {
    return [NSColor colorWithSRGBRed:((rgb >> 16) & 255) / 255.
        green:((rgb >> 8) & 255) / 255. blue:(rgb & 255) / 255. alpha:1.];
}
void bm_lyrics_panel_colors(unsigned sung, unsigned unsung) {
    currentLine.label.textColor = lyricRGB(sung);
    followingLine.label.textColor = lyricRGB(unsung);
}
int bm_lyrics_panel_fixture_colors(unsigned sung, unsigned unsung) {
    return getenv("BM_ISOLATED_FIXTURE") && panel.isVisible
        && [currentLine.label.textColor isEqual:lyricRGB(sung)]
        && [followingLine.label.textColor isEqual:lyricRGB(unsung)];
}

int bm_lyrics_panel_locked(void) { return panel.isVisible && panelLocked ? 1 : 0; }
int bm_lyrics_panel_visible(void) { return panel.isVisible ? 1 : 0; }
int bm_lyrics_panel_flags(void) {
    if (!panel.isVisible) return 0;
    return 1
        | (panel.level == NSFloatingWindowLevel ? 2 : 0)
        | ((panel.styleMask & NSWindowStyleMaskNonactivatingPanel) != 0 ? 4 : 0)
        | (panel.ignoresMouseEvents ? 8 : 0)
        | (!panel.isKeyWindow ? 16 : 0)
        | ((panel.collectionBehavior & NSWindowCollectionBehaviorCanJoinAllSpaces) != 0 ? 32 : 0);
}
unsigned bm_lyrics_panel_take_actions(void) {
    unsigned result = pendingActions;
    pendingActions = 0;
    return result;
}
void bm_lyrics_panel_playing(int playing) {
    if (!panel.isVisible) return;
    NSString *title = playing ? @"Ⅱ" : @"▶";
    if ([playButton.title isEqualToString:title]) return;
    playButton.title = title;
    playButton.accessibilityLabel = playButton.toolTip = playing ? @"暂停" : @"播放";
}
int bm_lyrics_reduce_motion(void) { return NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion ? 1 : 0; }
void bm_lyrics_panel_text(const char *current, const char *next) {
    if (!panel.isVisible) return;
    NSString *first = [NSString stringWithUTF8String:current] ?: @"";
    NSString *second = [NSString stringWithUTF8String:next] ?: @"";
    [currentLine setLine:first];
    [followingLine setLine:second];
}

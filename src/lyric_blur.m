#import <AppKit/AppKit.h>
#import <CoreImage/CoreImage.h>

// Rasterize only a single unwrapped lyric. Wrapped lines keep GPUI's native
// layout, and the active or hovered row always uses the real text element.
int bm_lyric_blur_alpha(const char *text, int width, int height, int scale,
                        int pointSize, float radius, unsigned char *output) {
    @autoreleasepool {
        NSString *line = [NSString stringWithUTF8String:text];
        if (!line.length || [line rangeOfCharacterFromSet:NSCharacterSet.newlineCharacterSet].location != NSNotFound) return 0;
        NSFont *font = [NSFont systemFontOfSize:pointSize weight:NSFontWeightSemibold];
        NSDictionary *attrs = @{NSFontAttributeName:font, NSForegroundColorAttributeName:NSColor.whiteColor};
        NSSize size = [line sizeWithAttributes:attrs];
        // The padded mask must not replace the normal wrapped GPUI element.
        if (size.width > width / scale - 16. || size.height > height / scale - 10.) return 0;

        CGColorSpaceRef color = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
        CGContextRef canvas = CGBitmapContextCreate(NULL, width, height, 8, width * 4, color, kCGImageAlphaPremultipliedLast);
        if (!canvas) { CGColorSpaceRelease(color); return 0; }
        [NSGraphicsContext saveGraphicsState];
        NSGraphicsContext.currentContext = [NSGraphicsContext graphicsContextWithCGContext:canvas flipped:NO];
        CGContextScaleCTM(canvas, scale, scale);
        [line drawAtPoint:NSMakePoint(8., (height / (CGFloat)scale - size.height) / 2.) withAttributes:attrs];
        [NSGraphicsContext restoreGraphicsState];

        CGImageRef source = CGBitmapContextCreateImage(canvas);
        CGContextRelease(canvas);
        if (!source) { CGColorSpaceRelease(color); return 0; }
        CIImage *mask = [CIImage imageWithCGImage:source];
        CGImageRelease(source);
        if (radius > 0.) {
            mask = [mask imageByApplyingFilter:@"CIGaussianBlur" withInputParameters:@{ kCIInputRadiusKey: @(radius * scale) }];
        }
        static CIContext *context;
        // Bounded lyric strips are cached by the desktop, so avoid a GPU readback.
        if (!context) context = [CIContext contextWithOptions:@{ kCIContextUseSoftwareRenderer: @YES }];
        [context render:mask toBitmap:output rowBytes:width bounds:CGRectMake(0, 0, width, height) format:kCIFormatA8 colorSpace:nil];
        CGColorSpaceRelease(color);
        return 1;
    }
}

#include <CoreFoundation/CoreFoundation.h>
#include <CoreGraphics/CoreGraphics.h>
#include <ImageIO/ImageIO.h>
#include <stdbool.h>
#include <stdio.h>
#include <string.h>

/* Standalone original geometric badge. No external or upstream artwork. */
static bool write_icon(const char *folder, int size, int scale) {
    const size_t pixels = (size_t)(size * scale);
    CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef c = CGBitmapContextCreate(NULL, pixels, pixels, 8, 0, space, kCGImageAlphaPremultipliedLast);
    if (!c) { CGColorSpaceRelease(space); return false; }
    const CGFloat unit = (CGFloat)pixels / 1024.;
    CGContextScaleCTM(c, unit, unit);

    CGPathRef badge = CGPathCreateWithRoundedRect(CGRectMake(91, 91, 842, 842), 214, 214, NULL);
    CGContextSaveGState(c);
    CGContextAddPath(c, badge);
    CGContextClip(c);
    const CGFloat channels[] = { .09, .24, .33, 1., .025, .11, .18, 1. };
    const CGFloat stops[] = { 0., 1. };
    CGGradientRef gradient = CGGradientCreateWithColorComponents(space, channels, stops, 2);
    CGContextDrawLinearGradient(c, gradient, CGPointMake(235, 910), CGPointMake(735, 126),
                                kCGGradientDrawsBeforeStartLocation | kCGGradientDrawsAfterEndLocation);
    CGGradientRelease(gradient);
    CGContextRestoreGState(c);

    CGContextSetLineWidth(c, 9.);
    CGContextSetRGBStrokeColor(c, .52, .82, .83, .35);
    CGContextAddPath(c, badge);
    CGContextStrokePath(c);
    CGPathRelease(badge);

    CGContextSetRGBFillColor(c, .69, .97, .92, 1.);
    const CGFloat heights[] = {133., 242., 405., 242., 133.};
    for (size_t i = 0; i < sizeof(heights)/sizeof(heights[0]); i++) {
        const CGFloat h = heights[i];
        CGPathRef bar = CGPathCreateWithRoundedRect(CGRectMake(237. + i*120., 512.-h/2., 70., h), 35., 35., NULL);
        CGContextAddPath(c, bar);
        CGContextFillPath(c);
        CGPathRelease(bar);
    }

    char filename[4096];
    int written = snprintf(filename, sizeof filename, "%s/icon_%dx%d%s.png", folder, size, size,
                           scale == 2 ? "@2x" : "");
    bool saved = false;
    if (written >= 0 && (size_t)written < sizeof filename) {
        CFURLRef url = CFURLCreateFromFileSystemRepresentation(NULL, (const UInt8 *)filename,
                                                              (CFIndex)strlen(filename), false);
        CGImageRef image = CGBitmapContextCreateImage(c);
        CGImageDestinationRef file = url && image ? CGImageDestinationCreateWithURL(url, CFSTR("public.png"), 1, NULL) : NULL;
        if (file) {
            CGImageDestinationAddImage(file, image, NULL);
            saved = CGImageDestinationFinalize(file);
            CFRelease(file);
        }
        if (image) CGImageRelease(image);
        if (url) CFRelease(url);
    }
    CGContextRelease(c);
    CGColorSpaceRelease(space);
    return saved;
}
int main(int argc, char **argv) {
    if (argc != 2) { fprintf(stderr, "Usage: macos-app-icon OUTPUT_ICONSET\n"); return 2; }
    const int sizes[] = {16, 32, 128, 256, 512};
    for (size_t i = 0; i < sizeof(sizes)/sizeof(sizes[0]); i++) {
        for (int scale = 1; scale <= 2; scale++) {
            if (!write_icon(argv[1], sizes[i], scale)) {
                fprintf(stderr, "Failed to write %dpx (%dx) icon\n", sizes[i], scale);
                return 1;
            }
        }
    }
    return 0;
}

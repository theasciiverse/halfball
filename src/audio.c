/* The sound device, through miniaudio (public domain or MIT-0). One stereo
 * float stream; the mixing is in audio.rs. */
#define MA_NO_ENCODING
#define MA_NO_DECODING
#define MA_NO_GENERATION
#define MA_NO_ENGINE
#define MA_NO_NODE_GRAPH
#define MA_NO_RESOURCE_MANAGER
#define MINIAUDIO_IMPLEMENTATION
#include "miniaudio.h"

typedef void (*hb_fill)(float *out, unsigned int frames);

static ma_device device;
static hb_fill fill;

static void callback(ma_device *d, void *out, const void *in, ma_uint32 frames)
{
    (void)d;
    (void)in;
    fill((float *)out, frames);
}

int hb_audio_start(hb_fill f, unsigned int rate)
{
    ma_device_config c = ma_device_config_init(ma_device_type_playback);
    c.playback.format = ma_format_f32;
    c.playback.channels = 2;
    c.sampleRate = rate;
    c.dataCallback = callback;
    fill = f;
    if (ma_device_init(NULL, &c, &device) != MA_SUCCESS) return 0;
    if (ma_device_start(&device) != MA_SUCCESS) {
        ma_device_uninit(&device);
        return 0;
    }
    return 1;
}

void hb_audio_stop(void)
{
    ma_device_uninit(&device);
}

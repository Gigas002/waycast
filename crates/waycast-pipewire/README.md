# waycast-pipewire

waycast's frame sink on PipeWire (`waycast_core::FrameSink`): publishes a video stream whose
buffers are the capture session's own. The compositor's dmabufs pass through untouched (the
format carries their DRM modifier); shared-memory frames go out as PipeWire memfd buffers.
Given buffers of both kinds, it offers both formats, dmabufs first, and frames are captured
into the kind the consumer takes. The consumer picks the highest frame rate, and the sink
reports it (`max_fps`). Nothing is converted or copied.

Needs `libpipewire-0.3` at build and run time.

License: BSD-2-Clause ([LICENSE](LICENSE)).

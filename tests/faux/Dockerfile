# Image used to record goldens from the real Pi CLI.
# Native linux/arm64 or linux/amd64; Pi is pure JavaScript so either works.
FROM node:22-bookworm

# Exact Pi release the goldens were recorded with. Changing it means regenerating goldens.
ARG PI_PACKAGE=@earendil-works/pi-coding-agent
ARG PI_VERSION=1.10.0

# python3 runs the faux server inside the container; bookworm's node image already ships it,
# the explicit check fails the build early if that ever changes.
RUN python3 --version \
 && npm install -g --ignore-scripts "${PI_PACKAGE}@${PI_VERSION}" \
 && npm cache clean --force \
 && pi --version

# Run as an unprivileged user with a fixed name and home so recorded paths are stable.
RUN useradd --create-home --uid 1001 --shell /bin/bash runner
USER runner
WORKDIR /home/runner

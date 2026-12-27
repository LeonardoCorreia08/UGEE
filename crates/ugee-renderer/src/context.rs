use crate::{GpuAdapterInfo, GpuCapabilities, RendererConfig, RendererError, wgpu};

/// Contexto central: mantém a instância, adaptador, dispositivo e fila vivos.
pub struct GraphicsContext {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    adapter_info: GpuAdapterInfo,
    capabilities: GpuCapabilities,
}

impl GraphicsContext {
    /// Inicializa a GPU sem criar janela, permitindo uso headless e testes.
    pub async fn initialize(config: RendererConfig) -> Result<Self, RendererError> {
        let instance = create_instance(config.backends);
        let adapter = request_adapter(&instance, &config, None).await?;
        Self::finish_initialization(instance, adapter, config).await
    }

    /// Inicializa a GPU já considerando a superfície da janela.
    ///
    /// Este é o caminho recomendado para aplicações desktop: o wgpu seleciona
    /// um adaptador compatível com a janela antes de criar o Device e a Queue.
    pub async fn initialize_with_surface<'window>(
        config: RendererConfig,
        target: impl Into<wgpu::SurfaceTarget<'window>>,
    ) -> Result<(Self, wgpu::Surface<'window>), RendererError> {
        let instance = create_instance(config.backends);
        let surface = instance.create_surface(target).map_err(|error| {
            RendererError::SurfaceCreationFailed {
                reason: error.to_string(),
            }
        })?;
        let adapter = request_adapter(&instance, &config, Some(&surface)).await?;
        let context = Self::finish_initialization(instance, adapter, config).await?;
        Ok((context, surface))
    }

    async fn finish_initialization(
        instance: wgpu::Instance,
        adapter: wgpu::Adapter,
        config: RendererConfig,
    ) -> Result<Self, RendererError> {
        let adapter_info = GpuAdapterInfo::from_adapter(&adapter);
        let capabilities = GpuCapabilities::from_adapter(&adapter);
        let required_limits = if config.conservative_limits {
            wgpu::Limits::downlevel_defaults()
        } else {
            adapter.limits()
        };
        let descriptor = wgpu::DeviceDescriptor {
            label: Some("UGEE Graphics Device"),
            required_features: wgpu::Features::empty(),
            required_limits,
            ..Default::default()
        };
        let (device, queue) = adapter.request_device(&descriptor).await.map_err(|error| {
            RendererError::DeviceCreationFailed {
                reason: error.to_string(),
            }
        })?;

        Ok(Self {
            instance,
            adapter,
            device,
            queue,
            adapter_info,
            capabilities,
        })
    }

    pub fn instance(&self) -> &wgpu::Instance {
        &self.instance
    }
    pub fn adapter(&self) -> &wgpu::Adapter {
        &self.adapter
    }
    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }
    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }
    pub fn adapter_info(&self) -> &GpuAdapterInfo {
        &self.adapter_info
    }
    pub fn capabilities(&self) -> &GpuCapabilities {
        &self.capabilities
    }

    /// Cria uma superfície a partir do handle de janela fornecido pela GUI.
    /// Para selecionar o adaptador compatível com a janela, prefira
    /// `initialize_with_surface`.
    pub fn create_surface<'window>(
        &self,
        target: impl Into<wgpu::SurfaceTarget<'window>>,
    ) -> Result<wgpu::Surface<'window>, RendererError> {
        self.instance
            .create_surface(target)
            .map_err(|error| RendererError::SurfaceCreationFailed {
                reason: error.to_string(),
            })
    }
}

async fn request_adapter(
    instance: &wgpu::Instance,
    config: &RendererConfig,
    compatible_surface: Option<&wgpu::Surface<'_>>,
) -> Result<wgpu::Adapter, RendererError> {
    instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: config.power_preference,
            force_fallback_adapter: config.force_fallback_adapter,
            compatible_surface,
            // O UGEE é um aplicativo confiável; não expõe limites da GPU a conteúdo remoto.
            apply_limit_buckets: false,
        })
        .await
        .map_err(|error| RendererError::AdapterUnavailable {
            reason: error.to_string(),
        })
}

/// Enumera os adaptadores disponíveis sem criar um Device.
pub async fn enumerate_adapters(backends: wgpu::Backends) -> Vec<GpuAdapterInfo> {
    let instance = create_instance(backends);
    instance
        .enumerate_adapters(backends)
        .await
        .iter()
        .map(GpuAdapterInfo::from_adapter)
        .collect()
}

fn create_instance(backends: wgpu::Backends) -> wgpu::Instance {
    let descriptor = wgpu::InstanceDescriptor {
        backends,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    };
    wgpu::Instance::new(descriptor)
}
